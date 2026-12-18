//! Tier 0 Instant Preview server stack (`PreviewHost`, `EsmMirror`, `LockResolver`, and
//! `/__ac/events` WebSocket bridge — Design Doc §1.2–1.8, P1-07 & P1-11).

pub mod esm_mirror;
pub mod events;
pub mod host;
pub mod lock;

pub use esm_mirror::{
    rewrite_esm_cdn_imports, validate_cdn_host, EsmFetchResult, EsmMirror, EsmMirrorConfig,
    EsmMirrorError, ALLOWED_CDN_HOSTS, DEFAULT_ESM_MAX_CONCURRENT, DEFAULT_ESM_QUOTA_BYTES,
    DEFAULT_ESM_TIMEOUT_SECS,
};
pub use events::{PreviewClientEvent, PreviewServerPush};
pub use host::{
    build_preview_csp, generate_random_hex_token, inject_nonce_into_html, PreviewHost,
    PreviewHostConfig, PublishedPreview,
};
pub use lock::{
    resolve_semver_from_versions, LockPackageEntry, LockResolver, PreviewLock, DEFAULT_PREVIEW_CDN,
    DEFAULT_PREVIEW_TARGET, DEFAULT_SHARED_PACKAGES,
};
