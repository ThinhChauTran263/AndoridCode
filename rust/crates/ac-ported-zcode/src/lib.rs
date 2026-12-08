//! Exact 1:1 Rust port of ZCode v4.2.0 BYOK Provider Catalog, 5-layer Rule Resolver,
//! Restricted CEL `model-option-map`, and API Wire Compatibility helpers.

pub mod cel;
pub mod gated;
pub mod resolver;
pub mod wire;

pub use cel::{evaluate_option_map, json_merge_patch, CelError};
pub use resolver::{
    builtin_catalog, resolve_all_templates, resolve_model_config, ResolvedModelConfig,
    ResolvedProviderTemplate, ZCodeApiType,
};
pub use wire::{
    build_endpoint_url, build_request_headers, normalize_anthropic_messages_endpoint,
    ANTHROPIC_API_VERSION,
};
