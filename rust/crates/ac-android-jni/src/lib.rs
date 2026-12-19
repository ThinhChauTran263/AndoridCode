//! Thin `:core` JNI lifecycle bridge (`libandroidcode.so`) for `dev.androidcode.app.core.CoreNativeBridge`
//! plus cross-platform testable `CoreRuntimeHandle`.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ac_backend::AndroidRuntimePaths;
use ac_daemon::CoreDaemon;
use ac_protocol::v1::SystemHealthEvent;
use ac_zcode_bridge::BridgeHandle;
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;
use zeroize::{Zeroize, Zeroizing};

pub const JNI_OK: i32 = 0;
pub const JNI_ERR_ALREADY_RUNNING: i32 = -1;
pub const JNI_ERR_NOT_RUNNING: i32 = -2;
pub const JNI_ERR_INVALID_ARG: i32 = -3;
pub const JNI_ERR_RUNTIME: i32 = -4;
pub const JNI_ERR_PANIC: i32 = -5;

struct RunningCore {
    runtime: Runtime,
    daemon: Arc<CoreDaemon>,
    shutdown: CancellationToken,
    bound_tcp_addr: Option<SocketAddr>,
    socket_path: Option<PathBuf>,
    ws_bridge: Option<BridgeHandle>,
}

/// Lifecycle handle managing the background Tokio runtime and `CoreDaemon` instance.
/// Shared by Android JNI entrypoints and host-side integration tests.
#[derive(Default)]
pub struct CoreRuntimeHandle {
    state: Mutex<Option<RunningCore>>,
}

impl CoreRuntimeHandle {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        self.state.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn daemon(&self) -> Option<Arc<CoreDaemon>> {
        self.state
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|r| Arc::clone(&r.daemon)))
    }

    pub fn bound_tcp_addr(&self) -> Option<SocketAddr> {
        self.state
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|r| r.bound_tcp_addr))
    }

    pub fn socket_path(&self) -> Option<PathBuf> {
        self.state
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|r| r.socket_path.clone()))
    }

    pub fn ws_bridge_port(&self) -> u16 {
        self.state
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|r| r.ws_bridge.as_ref().map(|b| b.port)))
            .unwrap_or(0)
    }

    pub fn ws_bridge_token(&self) -> String {
        self.state
            .lock()
            .ok()
            .and_then(|g| {
                g.as_ref()
                    .and_then(|r| r.ws_bridge.as_ref().map(|b| b.token.clone()))
            })
            .unwrap_or_default()
    }

    /// Starts the embedded `CoreDaemon` on Unix domain socket (`#[cfg(unix)]`) or loopback TCP
    /// (`#[cfg(not(unix))]` host fallback).
    pub fn start_core(
        &self,
        files_dir: PathBuf,
        cache_dir: PathBuf,
        native_lib_dir: PathBuf,
        socket_path: PathBuf,
        app_id: String,
    ) -> Result<(), i32> {
        if app_id.trim().is_empty() {
            return Err(JNI_ERR_INVALID_ARG);
        }

        let mut guard = self.state.lock().map_err(|_| JNI_ERR_RUNTIME)?;
        if guard.is_some() {
            return Err(JNI_ERR_ALREADY_RUNNING);
        }

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("androidcode-core")
            .enable_all()
            .build()
            .map_err(|_| JNI_ERR_RUNTIME)?;

        let paths = AndroidRuntimePaths {
            app_id,
            files_dir,
            cache_dir,
            native_lib_dir,
        };
        let daemon = CoreDaemon::new(paths).map_err(|_| JNI_ERR_RUNTIME)?;
        let shutdown = CancellationToken::new();

        #[cfg(not(unix))]
        let (tcp_listener, bound_tcp_addr) = {
            let listener = runtime
                .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
                .map_err(|_| JNI_ERR_RUNTIME)?;
            let addr = listener.local_addr().ok();
            (listener, addr)
        };

        let ws_bridge = runtime
            .block_on(daemon.start_zcode_bridge())
            .map_err(|_| JNI_ERR_RUNTIME)?;

        #[cfg(unix)]
        let bound_tcp_addr = {
            let d = Arc::clone(&daemon);
            let sock = socket_path.clone();
            let s = shutdown.clone();
            runtime.spawn(async move {
                if let Err(e) = d.serve_unix(&sock, s).await {
                    tracing::error!("Unix IPC server exited with error: {e}");
                }
            });
            None
        };

        #[cfg(not(unix))]
        {
            let d = Arc::clone(&daemon);
            let s = shutdown.clone();
            runtime.spawn(async move {
                if let Err(e) = d.serve_tcp(tcp_listener, s).await {
                    tracing::error!("TCP IPC server exited with error: {e}");
                }
            });
        }

        *guard = Some(RunningCore {
            runtime,
            daemon,
            shutdown,
            bound_tcp_addr,
            socket_path: Some(socket_path),
            ws_bridge: Some(ws_bridge),
        });
        Ok(())
    }

    /// Starts the embedded `CoreDaemon` explicitly bound to a loopback TCP address (ideal for host tests).
    pub fn start_core_tcp(
        &self,
        paths: AndroidRuntimePaths,
        bind_addr: &str,
    ) -> Result<SocketAddr, i32> {
        let mut guard = self.state.lock().map_err(|_| JNI_ERR_RUNTIME)?;
        if guard.is_some() {
            return Err(JNI_ERR_ALREADY_RUNNING);
        }

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("androidcode-core-tcp")
            .enable_all()
            .build()
            .map_err(|_| JNI_ERR_RUNTIME)?;

        let daemon = CoreDaemon::new(paths).map_err(|_| JNI_ERR_RUNTIME)?;
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind(bind_addr))
            .map_err(|_| JNI_ERR_RUNTIME)?;
        let addr = listener.local_addr().map_err(|_| JNI_ERR_RUNTIME)?;
        let ws_bridge = runtime
            .block_on(daemon.start_zcode_bridge())
            .map_err(|_| JNI_ERR_RUNTIME)?;
        let shutdown = CancellationToken::new();

        let d = Arc::clone(&daemon);
        let s = shutdown.clone();
        runtime.spawn(async move {
            let _ = d.serve_tcp(listener, s).await;
        });

        *guard = Some(RunningCore {
            runtime,
            daemon,
            shutdown,
            bound_tcp_addr: Some(addr),
            socket_path: None,
            ws_bridge: Some(ws_bridge),
        });
        Ok(addr)
    }

    pub fn stop_core(&self) {
        let running = self.state.lock().ok().and_then(|mut g| g.take());
        if let Some(core) = running {
            core.daemon.notification_hub.close();
            if let Some(ref bridge) = core.ws_bridge {
                bridge.stop();
            }
            core.shutdown.cancel();
            core.runtime.block_on(core.daemon.shutdown_sessions());
            core.runtime
                .shutdown_timeout(std::time::Duration::from_secs(2));
        }
    }

    pub fn poll_notification_event(&self, timeout_ms: u64) -> String {
        let Some(daemon) = self.daemon() else {
            return String::new();
        };
        daemon
            .notification_hub
            .poll_json(std::time::Duration::from_millis(timeout_ms.clamp(10, 5_000)))
            .unwrap_or_default()
    }

    pub fn respond_notification_interaction(
        &self,
        session_id: &str,
        interaction_id: &str,
        kind: &str,
        option_id: &str,
        free_text: &str,
    ) -> bool {
        let Some(daemon) = self.daemon() else {
            return false;
        };
        daemon.resolve_notification_interaction(
            session_id,
            interaction_id,
            kind,
            option_id,
            free_text,
        )
    }

    pub fn active_agent_count(&self) -> usize {
        self.daemon()
            .map(|d| d.notification_hub.active_count())
            .unwrap_or(0)
    }

    pub fn push_ca_certs_der(&self, certs_der: Vec<Vec<u8>>) -> Result<usize, i32> {
        let daemon = self.daemon().ok_or(JNI_ERR_NOT_RUNNING)?;
        daemon
            .push_ca_certs_der(certs_der)
            .map_err(|_| JNI_ERR_RUNTIME)
    }

    /// Ingests raw UTF-8 secret bytes into the in-memory `SecretStore` and IMMEDIATELY
    /// zeroizes `secret_utf8` in place regardless of success or error.
    pub fn put_secret_bytes(&self, credential_ref: &str, secret_utf8: &mut [u8]) -> i32 {
        if credential_ref.trim().is_empty() {
            secret_utf8.zeroize();
            return JNI_ERR_INVALID_ARG;
        }
        let Some(daemon) = self.daemon() else {
            secret_utf8.zeroize();
            return JNI_ERR_NOT_RUNNING;
        };

        let res = match std::str::from_utf8(secret_utf8) {
            Ok(s) => {
                let owned = Zeroizing::new(s.to_string());
                daemon.put_secret(credential_ref, (*owned).clone());
                JNI_OK
            }
            Err(_) => JNI_ERR_INVALID_ARG,
        };
        secret_utf8.zeroize();
        res
    }

    pub fn delete_secret(&self, credential_ref: &str) -> i32 {
        if credential_ref.trim().is_empty() {
            return JNI_ERR_INVALID_ARG;
        }
        let Some(daemon) = self.daemon() else {
            return JNI_ERR_NOT_RUNNING;
        };
        daemon.delete_secret(credential_ref);
        JNI_OK
    }

    pub fn set_vault_policy_public_keys(
        &self,
        auth_pubkey: Option<[u8; 65]>,
        raise_pubkey: Option<[u8; 65]>,
        auth_per_use_enforced: bool,
    ) -> i32 {
        let Some(daemon) = self.daemon() else {
            return JNI_ERR_NOT_RUNNING;
        };
        daemon.set_vault_policy_public_keys(auth_pubkey, raise_pubkey, auth_per_use_enforced);
        JNI_OK
    }

    pub fn notify_system_state(
        &self,
        thermal_status: u32,
        is_network_available: bool,
        avail_mem_mb: u32,
    ) -> Option<SystemHealthEvent> {
        let daemon = self.daemon()?;
        Some(daemon.notify_system_state(thermal_status, is_network_available, avail_mem_mb))
    }

    pub fn set_device_bridge(&self, bridge: Arc<dyn ac_tools::DeviceBridge>) -> bool {
        let Some(daemon) = self.daemon() else {
            return false;
        };
        let flavor = if bridge.is_sideload_build() {
            ac_backend::DistributionFlavor::Sideload
        } else {
            ac_backend::DistributionFlavor::Play
        };
        daemon.connectors.set_device_bridge(Arc::clone(&bridge));
        daemon.model_oauth.set_device_bridge(bridge);
        // C14 / P4-04: same flavor decides whether failed T1 commands may propose T2A (sideload only).
        daemon.backend_router.set_distribution_flavor(flavor);
        // C14 / P2-07: PRoot exists only in the sideload build (I-1); `play` clears the slot and is refused.
        let _ = daemon
            .backend_router
            .enable_proot_linux(daemon.paths.clone(), flavor);
        true
    }

    pub fn sync_connectors(&self) {
        let Ok(guard) = self.state.lock() else {
            return;
        };
        if let Some(running) = guard.as_ref() {
            let daemon = Arc::clone(&running.daemon);
            running.runtime.spawn(async move {
                daemon.connectors.sync_connected_mcp_connectors().await;
                daemon.model_oauth.rehydrate_from_storage().await;
            });
        }
    }
}

#[cfg(target_os = "android")]
fn global_runtime() -> &'static CoreRuntimeHandle {
    static HANDLE: std::sync::OnceLock<CoreRuntimeHandle> = std::sync::OnceLock::new();
    HANDLE.get_or_init(CoreRuntimeHandle::new)
}

#[cfg(target_os = "android")]
mod android_jni_exports {
    use std::path::PathBuf;
    use std::sync::Arc;

    use jni::objects::{JByteArray, JObject, JObjectArray, JString};
    use jni::sys::{jboolean, jbyte, jint, jstring};
    use jni::JNIEnv;
    use zeroize::Zeroizing;

    use crate::{
        global_runtime, JNI_ERR_INVALID_ARG, JNI_ERR_PANIC, JNI_ERR_RUNTIME, JNI_OK,
    };

    fn extract_jstring<'local>(env: &mut JNIEnv<'local>, s: &JString<'local>) -> Option<String> {
        if s.is_null() {
            return None;
        }
        env.get_string(s).ok().map(|js| js.into())
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeStartCore<'local>(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        files_dir: JString<'local>,
        cache_dir: JString<'local>,
        native_lib_dir: JString<'local>,
        socket_path: JString<'local>,
        app_id: JString<'local>,
    ) -> jint {
        android_logger::init_once(
            android_logger::Config::default().with_tag("AndroidCodeCore"),
        );

        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(f_dir) = extract_jstring(&mut env, &files_dir) else {
                return JNI_ERR_INVALID_ARG;
            };
            let Some(c_dir) = extract_jstring(&mut env, &cache_dir) else {
                return JNI_ERR_INVALID_ARG;
            };
            let Some(n_dir) = extract_jstring(&mut env, &native_lib_dir) else {
                return JNI_ERR_INVALID_ARG;
            };
            let Some(s_path) = extract_jstring(&mut env, &socket_path) else {
                return JNI_ERR_INVALID_ARG;
            };
            let Some(app) = extract_jstring(&mut env, &app_id) else {
                return JNI_ERR_INVALID_ARG;
            };

            match global_runtime().start_core(
                PathBuf::from(f_dir),
                PathBuf::from(c_dir),
                PathBuf::from(n_dir),
                PathBuf::from(s_path),
                app,
            ) {
                Ok(()) => JNI_OK,
                Err(code) => code,
            }
        }));
        res.unwrap_or(JNI_ERR_PANIC)
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeStopCore<'local>(
        _env: JNIEnv<'local>,
        _this: JObject<'local>,
    ) {
        let _ = std::panic::catch_unwind(|| {
            global_runtime().stop_core();
        });
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativePushCaCertsDer<
        'local,
    >(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        certs_der: JObjectArray<'local>,
    ) -> jint {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if certs_der.is_null() {
                return JNI_ERR_INVALID_ARG;
            }
            let Ok(len) = env.get_array_length(&certs_der) else {
                return JNI_ERR_INVALID_ARG;
            };
            let mut certs = Vec::with_capacity(len.max(0) as usize);
            for i in 0..len {
                let Ok(elem) = env.get_object_array_element(&certs_der, i) else {
                    return JNI_ERR_RUNTIME;
                };
                if elem.is_null() {
                    continue;
                }
                let byte_arr = JByteArray::from(elem);
                if let Ok(bytes) = env.convert_byte_array(&byte_arr) {
                    certs.push(bytes);
                }
            }
            match global_runtime().push_ca_certs_der(certs) {
                Ok(n) => n as jint,
                Err(code) => code,
            }
        }));
        res.unwrap_or(JNI_ERR_PANIC)
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativePutSecret<'local>(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        credential_ref: JString<'local>,
        secret_utf8: JByteArray<'local>,
    ) -> jint {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if secret_utf8.is_null() {
                return JNI_ERR_INVALID_ARG;
            }
            let Some(cred_ref) = extract_jstring(&mut env, &credential_ref) else {
                return JNI_ERR_INVALID_ARG;
            };
            let Ok(raw_vec) = env.convert_byte_array(&secret_utf8) else {
                return JNI_ERR_INVALID_ARG;
            };
            // Immediately zeroize JVM byte[] in place after copying to Rust Zeroizing buffer
            let zeros = vec![0 as jbyte; raw_vec.len()];
            let _ = env.set_byte_array_region(&secret_utf8, 0, &zeros);

            let mut secret_buf = Zeroizing::new(raw_vec);
            global_runtime().put_secret_bytes(&cred_ref, secret_buf.as_mut_slice())
        }));
        res.unwrap_or(JNI_ERR_PANIC)
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeDeleteSecret<
        'local,
    >(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        credential_ref: JString<'local>,
    ) -> jint {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(cred_ref) = extract_jstring(&mut env, &credential_ref) else {
                return JNI_ERR_INVALID_ARG;
            };
            global_runtime().delete_secret(&cred_ref)
        }));
        res.unwrap_or(JNI_ERR_PANIC)
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeSetVaultPolicyPublicKeys<
        'local,
    >(
        env: JNIEnv<'local>,
        _this: JObject<'local>,
        auth_pubkey_65: JByteArray<'local>,
        raise_pubkey_65: JByteArray<'local>,
        auth_per_use_enforced: jboolean,
    ) -> jint {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let auth_pub = if auth_pubkey_65.is_null() {
                None
            } else {
                let Ok(v) = env.convert_byte_array(&auth_pubkey_65) else {
                    return JNI_ERR_INVALID_ARG;
                };
                match <[u8; 65]>::try_from(v.as_slice()) {
                    Ok(arr) if arr[0] == 0x04 => Some(arr),
                    _ => return JNI_ERR_INVALID_ARG,
                }
            };
            let raise_pub = if raise_pubkey_65.is_null() {
                None
            } else {
                let Ok(v) = env.convert_byte_array(&raise_pubkey_65) else {
                    return JNI_ERR_INVALID_ARG;
                };
                match <[u8; 65]>::try_from(v.as_slice()) {
                    Ok(arr) if arr[0] == 0x04 => Some(arr),
                    _ => return JNI_ERR_INVALID_ARG,
                }
            };
            global_runtime().set_vault_policy_public_keys(
                auth_pub,
                raise_pub,
                auth_per_use_enforced != 0,
            )
        }));
        res.unwrap_or(JNI_ERR_PANIC)
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeNotifySystemState<
        'local,
    >(
        _env: JNIEnv<'local>,
        _this: JObject<'local>,
        thermal_status: jint,
        is_network_available: jboolean,
        avail_mem_mb: jint,
    ) {
        let _ = std::panic::catch_unwind(|| {
            global_runtime().notify_system_state(
                thermal_status.max(0) as u32,
                is_network_available != 0,
                avail_mem_mb.max(0) as u32,
            );
        });
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeGetWsBridgePort<
        'local,
    >(
        _env: JNIEnv<'local>,
        _this: JObject<'local>,
    ) -> jint {
        let res = std::panic::catch_unwind(|| global_runtime().ws_bridge_port() as jint);
        res.unwrap_or(0)
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeGetWsBridgeToken<
        'local,
    >(
        env: JNIEnv<'local>,
        _this: JObject<'local>,
    ) -> jstring {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let token = global_runtime().ws_bridge_token();
            env.new_string(token)
                .map(|s| s.into_raw())
                .unwrap_or(std::ptr::null_mut())
        }));
        res.unwrap_or(std::ptr::null_mut())
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativePollNotificationEvent<
        'local,
    >(
        env: JNIEnv<'local>,
        _this: JObject<'local>,
        timeout_ms: jint,
    ) -> jstring {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let payload = global_runtime().poll_notification_event(timeout_ms.max(10) as u64);
            env.new_string(payload)
                .map(|s| s.into_raw())
                .unwrap_or(std::ptr::null_mut())
        }));
        res.unwrap_or(std::ptr::null_mut())
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeRespondInteraction<
        'local,
    >(
        mut env: JNIEnv<'local>,
        _this: JObject<'local>,
        session_id: JString<'local>,
        interaction_id: JString<'local>,
        kind: JString<'local>,
        option_id: JString<'local>,
        free_text: JString<'local>,
    ) -> jboolean {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let sid = extract_jstring(&mut env, &session_id).unwrap_or_default();
            let Some(iid) = extract_jstring(&mut env, &interaction_id) else {
                return 0;
            };
            let k = extract_jstring(&mut env, &kind).unwrap_or_default();
            let opt = extract_jstring(&mut env, &option_id).unwrap_or_default();
            let txt = extract_jstring(&mut env, &free_text).unwrap_or_default();
            if global_runtime().respond_notification_interaction(&sid, &iid, &k, &opt, &txt) {
                1
            } else {
                0
            }
        }));
        res.unwrap_or(0)
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeGetActiveAgentCount<
        'local,
    >(
        _env: JNIEnv<'local>,
        _this: JObject<'local>,
    ) -> jint {
        let res = std::panic::catch_unwind(|| global_runtime().active_agent_count() as jint);
        res.unwrap_or(0)
    }

    struct JniDeviceBridge {
        jvm: jni::JavaVM,
        host_ref: jni::objects::GlobalRef,
        sideload: bool,
    }

    impl ac_tools::DeviceBridge for JniDeviceBridge {
        fn invoke_device_tool(
            &self,
            tool_name: &str,
            args_json: &str,
        ) -> Result<String, ac_tools::DeviceBridgeError> {
            let mut env = self.jvm.attach_current_thread().map_err(|e| {
                ac_tools::DeviceBridgeError::Failed {
                    message: format!("JNI attach thread failed: {e}"),
                }
            })?;
            let j_tool = env.new_string(tool_name).map_err(|e| {
                ac_tools::DeviceBridgeError::Failed {
                    message: format!("JNI new_string(tool): {e}"),
                }
            })?;
            let j_args = env.new_string(args_json).map_err(|e| {
                ac_tools::DeviceBridgeError::Failed {
                    message: format!("JNI new_string(args): {e}"),
                }
            })?;
            let val = env
                .call_method(
                    self.host_ref.as_obj(),
                    "invokeToolFromNative",
                    "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[(&j_tool).into(), (&j_args).into()],
                )
                .map_err(|e| {
                    let _ = env.exception_clear();
                    ac_tools::DeviceBridgeError::Failed {
                        message: format!("JNI invokeToolFromNative failed: {e}"),
                    }
                })?;
            let obj = val.l().map_err(|e| ac_tools::DeviceBridgeError::Failed {
                message: format!("JNI return type mismatch: {e}"),
            })?;
            let raw = extract_jstring(&mut env, &JString::from(obj)).unwrap_or_default();
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) {
                if parsed.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    if let Some(data) = parsed.get("data") {
                        return Ok(if let Some(s) = data.as_str() {
                            s.to_string()
                        } else {
                            data.to_string()
                        });
                    }
                    return Ok(raw);
                }
                let kind = parsed.get("kind").and_then(|v| v.as_str()).unwrap_or("failed");
                let msg = parsed
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Device connector call failed")
                    .to_string();
                return match kind {
                    "needs_permission" => Err(ac_tools::DeviceBridgeError::NeedsPermission {
                        permission: parsed
                            .get("permission")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        rationale: msg,
                    }),
                    "unavailable" => Err(ac_tools::DeviceBridgeError::Unavailable { reason: msg }),
                    _ => Err(ac_tools::DeviceBridgeError::Failed { message: msg }),
                };
            }
            Ok(raw)
        }

        fn check_permissions(
            &self,
            permissions: &[String],
        ) -> std::collections::BTreeMap<String, bool> {
            let mut out = std::collections::BTreeMap::new();
            if permissions.is_empty() {
                return out;
            }
            let Ok(mut env) = self.jvm.attach_current_thread() else {
                return out;
            };
            let csv = permissions.join(",");
            let Ok(j_csv) = env.new_string(&csv) else {
                return out;
            };
            let res = env.call_method(
                self.host_ref.as_obj(),
                "checkPermissionsFromNative",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[(&j_csv).into()],
            );
            let Ok(val) = res else {
                let _ = env.exception_clear();
                return out;
            };
            let Ok(obj) = val.l() else {
                return out;
            };
            let raw = extract_jstring(&mut env, &JString::from(obj)).unwrap_or_default();
            if let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&raw) {
                for (k, v) in map {
                    out.insert(k, v.as_bool().unwrap_or(false));
                }
            }
            out
        }

        fn is_sideload_build(&self) -> bool {
            self.sideload
        }

        fn persist_secret(&self, credential_ref: &str, value_json: &str) -> bool {
            let Ok(mut env) = self.jvm.attach_current_thread() else {
                return false;
            };
            let (Ok(j_ref), Ok(j_val)) = (env.new_string(credential_ref), env.new_string(value_json)) else {
                return false;
            };
            let res = env.call_method(
                self.host_ref.as_obj(),
                "persistSecretFromNative",
                "(Ljava/lang/String;Ljava/lang/String;)Z",
                &[(&j_ref).into(), (&j_val).into()],
            );
            match res {
                Ok(v) => v.z().unwrap_or(false),
                Err(_) => {
                    let _ = env.exception_clear();
                    false
                }
            }
        }

        fn delete_persisted_secret(&self, credential_ref: &str) -> bool {
            let Ok(mut env) = self.jvm.attach_current_thread() else {
                return false;
            };
            let Ok(j_ref) = env.new_string(credential_ref) else {
                return false;
            };
            let res = env.call_method(
                self.host_ref.as_obj(),
                "deleteSecretFromNative",
                "(Ljava/lang/String;)Z",
                &[(&j_ref).into()],
            );
            match res {
                Ok(v) => v.z().unwrap_or(false),
                Err(_) => {
                    let _ = env.exception_clear();
                    false
                }
            }
        }
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeAttachDeviceBridge<
        'local,
    >(
        env: JNIEnv<'local>,
        _this: JObject<'local>,
        host: JObject<'local>,
        is_sideload: jboolean,
    ) -> jboolean {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if host.is_null() {
                return 0;
            }
            let Ok(jvm) = env.get_java_vm() else {
                return 0;
            };
            let Ok(global_ref) = env.new_global_ref(host) else {
                return 0;
            };
            let bridge: Arc<dyn ac_tools::DeviceBridge> = Arc::new(JniDeviceBridge {
                jvm,
                host_ref: global_ref,
                sideload: is_sideload != 0,
            });
            if global_runtime().set_device_bridge(bridge) {
                1
            } else {
                0
            }
        }));
        res.unwrap_or(0)
    }

    #[no_mangle]
    pub extern "system" fn Java_dev_androidcode_app_core_CoreNativeBridge_nativeSyncConnectors<
        'local,
    >(
        _env: JNIEnv<'local>,
        _this: JObject<'local>,
    ) {
        let _ = std::panic::catch_unwind(|| {
            global_runtime().sync_connectors();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_protocol::v1::{
        client_envelope, server_envelope, ClientEnvelope, HelloRequest, ProviderCatalogRequest,
        ServerEnvelope,
    };
    use ac_protocol::{read_frame, write_frame, PROTOCOL_VERSION};
    use tempfile::TempDir;

    #[test]
    fn runtime_handle_lifecycle_secret_zeroization_ca_certs_and_system_state() {
        let tmp = TempDir::new().expect("tempdir");
        let handle = CoreRuntimeHandle::new();

        // Rejects secret ingestion when stopped and still zeroizes caller slice!
        let mut before_start = b"transient-secret-value".to_vec();
        assert_eq!(
            handle.put_secret_bytes("cred_1", &mut before_start),
            JNI_ERR_NOT_RUNNING
        );
        assert!(
            before_start.iter().all(|&b| b == 0),
            "secret buffer must be zeroized even on error"
        );

        // Before start, WS bridge port is 0 and token is empty
        assert_eq!(handle.ws_bridge_port(), 0);
        assert!(handle.ws_bridge_token().is_empty());

        handle
            .start_core(
                tmp.path().join("files"),
                tmp.path().join("cache"),
                tmp.path().join("lib"),
                tmp.path().join("files").join("run").join("core.sock"),
                "dev.androidcode.app".into(),
            )
            .expect("start_core");
        assert!(handle.is_running());

        // WS bridge started automatically with non-zero port and 64-char hex token
        let ws_port = handle.ws_bridge_port();
        let ws_token = handle.ws_bridge_token();
        assert!(ws_port > 0, "ws_bridge_port must be non-zero");
        assert_eq!(ws_token.len(), 64, "ws_bridge_token must be 64-char hex");
        assert!(
            ws_token.chars().all(|c| c.is_ascii_hexdigit()),
            "ws_bridge_token must be valid hex"
        );

        // Double start returns JNI_ERR_ALREADY_RUNNING
        assert_eq!(
            handle.start_core(
                tmp.path().join("files"),
                tmp.path().join("cache"),
                tmp.path().join("lib"),
                tmp.path().join("files").join("run").join("core.sock"),
                "dev.androidcode.app".into(),
            ),
            Err(JNI_ERR_ALREADY_RUNNING)
        );

        // Secret put zeroizes input buffer immediately and stores in daemon SecretStore
        let mut secret_bytes = b"runtime-api-token-xyz".to_vec();
        assert_eq!(handle.put_secret_bytes("cred_1", &mut secret_bytes), JNI_OK);
        assert!(
            secret_bytes.iter().all(|&b| b == 0),
            "secret buffer must be zeroized immediately after ingestion"
        );
        assert!(handle.daemon().expect("daemon").has_secret("cred_1"));

        // Secret delete clears credential
        assert_eq!(handle.delete_secret("cred_1"), JNI_OK);
        assert!(!handle.daemon().expect("daemon").has_secret("cred_1"));

        // Push CA certs DER (empty bundle succeeds with count 0; invalid certs skipped cleanly)
        assert_eq!(handle.push_ca_certs_der(Vec::new()), Ok(0));

        // Notify system state updates ResourceGuard
        let ev = handle
            .notify_system_state(2, true, 450)
            .expect("health event");
        assert!(ev.degraded_mode_active);
        assert_eq!(ev.warning_code, "LOW_MEMORY");

        // Verify live Protobuf RPC works against the started handle (on TCP host fallback)
        if let Some(addr) = handle.bound_tcp_addr() {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("test rt");
            rt.block_on(async move {
                let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
                write_frame(
                    &mut stream,
                    &ClientEnvelope {
                        request_id: 1,
                        payload: Some(client_envelope::Payload::Hello(HelloRequest {
                            protocol_version: PROTOCOL_VERSION,
                            client_build: "jni-host-test".into(),
                        })),
                    },
                )
                .await
                .expect("write hello");
                let ack: ServerEnvelope = read_frame(&mut stream).await.expect("read ack");
                assert!(matches!(
                    ack.payload,
                    Some(server_envelope::Payload::HelloAck(_))
                ));

                write_frame(
                    &mut stream,
                    &ClientEnvelope {
                        request_id: 2,
                        payload: Some(client_envelope::Payload::ProviderCatalog(
                            ProviderCatalogRequest {},
                        )),
                    },
                )
                .await
                .expect("write catalog");
                let cat: ServerEnvelope = read_frame(&mut stream).await.expect("read catalog");
                let Some(server_envelope::Payload::ProviderCatalog(c)) = cat.payload else {
                    panic!("expected provider catalog");
                };
                assert_eq!(c.presets.len(), 37);
            });
        }

        handle.stop_core();
        assert!(!handle.is_running());
        assert_eq!(handle.ws_bridge_port(), 0);
        assert!(handle.ws_bridge_token().is_empty());

        // Verify clean restartability after stop_core
        handle
            .start_core(
                tmp.path().join("files"),
                tmp.path().join("cache"),
                tmp.path().join("lib"),
                tmp.path().join("files").join("run").join("core.sock"),
                "dev.androidcode.app".into(),
            )
            .expect("restart start_core");
        assert!(handle.is_running());
        assert!(handle.ws_bridge_port() > 0);
        assert_eq!(handle.ws_bridge_token().len(), 64);
        handle.stop_core();
        assert!(!handle.is_running());
    }
}
