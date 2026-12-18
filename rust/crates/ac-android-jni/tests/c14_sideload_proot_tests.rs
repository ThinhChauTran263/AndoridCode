//! C14 / P2-07 (RED first): the JNI layer enables the PRoot backend only when the host app reports a
//! sideload build (`DeviceBridge::is_sideload_build`). A `play` build never gets it (I-1), so Settings ->
//! Runtime Environments shows a real `needs_setup` for sideload instead of a permanent `unavailable`.

use std::collections::BTreeMap;
use std::sync::Arc;

use ac_backend::BackendKind;
use ac_tools::{DeviceBridge, DeviceBridgeError};
use androidcode::CoreRuntimeHandle;
use tempfile::TempDir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct FlavorBridge {
    sideload: bool,
}

impl DeviceBridge for FlavorBridge {
    fn invoke_device_tool(&self, _tool: &str, _args: &str) -> Result<String, DeviceBridgeError> {
        Err(DeviceBridgeError::Failed {
            message: "not used in this test".into(),
        })
    }

    fn check_permissions(&self, _permissions: &[String]) -> BTreeMap<String, bool> {
        BTreeMap::new()
    }

    fn is_sideload_build(&self) -> bool {
        self.sideload
    }
}

fn started_handle(tmp: &TempDir) -> TestResult<CoreRuntimeHandle> {
    let handle = CoreRuntimeHandle::new();
    handle
        .start_core(
            tmp.path().join("files"),
            tmp.path().join("cache"),
            tmp.path().join("lib"),
            tmp.path().join("files").join("run").join("core.sock"),
            "dev.androidcode.app.sideload".into(),
        )
        .map_err(|code| format!("start_core failed with code {code}"))?;
    Ok(handle)
}

#[test]
fn sideload_bridge_enables_the_proot_backend() -> TestResult {
    let tmp = TempDir::new()?;
    let handle = started_handle(&tmp)?;
    let daemon = handle.daemon().ok_or("core daemon not started")?;
    assert!(daemon
        .backend_router
        .resolve(BackendKind::ProotLinux)
        .is_err());

    assert!(handle.set_device_bridge(Arc::new(FlavorBridge { sideload: true })));

    let backend = daemon.backend_router.resolve(BackendKind::ProotLinux)?;
    assert_eq!(backend.kind(), BackendKind::ProotLinux);
    // C14 / P4-04: the router uses the same flavor to decide T1 -> T2A escalation proposals.
    assert_eq!(
        daemon.backend_router.distribution_flavor(),
        ac_backend::DistributionFlavor::Sideload
    );
    Ok(())
}

#[test]
fn play_bridge_never_enables_the_proot_backend() -> TestResult {
    let tmp = TempDir::new()?;
    let handle = started_handle(&tmp)?;

    assert!(handle.set_device_bridge(Arc::new(FlavorBridge { sideload: false })));

    let daemon = handle.daemon().ok_or("core daemon not started")?;
    assert!(daemon
        .backend_router
        .resolve(BackendKind::ProotLinux)
        .is_err());
    assert_eq!(
        daemon.backend_router.distribution_flavor(),
        ac_backend::DistributionFlavor::Play
    );
    Ok(())
}
