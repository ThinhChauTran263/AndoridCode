//! Pure-Rust OAuth provider catalog, authentication flows, token refresh, and
//! live quota tracking ported from `9router` (MIT License) for AndroidCode.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod crypto_auth;
pub mod gated;
pub mod oauth_flow;
pub mod quota_fetch;
pub mod token_refresh;

pub use catalog::{
    all_providers, find_provider, normalize_provider_id, OAuthModelSpec, OAuthProviderSpec,
};
pub use oauth_flow::{
    exchange_auth_callback, poll_device_flow, start_oauth_flow, validate_direct_credential,
    OAuthPollOutcome, OAuthStartOptions, OAuthStartResult, OAuthTokenBundle, PendingOAuthSession,
};
pub use quota_fetch::{
    fetch_provider_quota, QuotaFetchResult, CLAUDE_REFRESH_INTERVAL_MS,
    DEFAULT_REFRESH_INTERVAL_MS, DEPLETED_QUOTA_THRESHOLD,
};
pub use token_refresh::{
    refresh_copilot_token, refresh_provider_token, RefreshOutcome, TokenRefreshDeduplicator,
};
