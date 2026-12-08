use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelWeights {
    pub input: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub cache_write_1h: f64,
    pub output: f64,
    pub is_fallback: bool,
}

pub const WEIGHTS_CLAUDE: ModelWeights = ModelWeights {
    input: 1.0,
    cache_read: 0.10,
    cache_write: 1.25,
    cache_write_1h: 2.0,
    output: 5.0,
    is_fallback: false,
};

pub const WEIGHTS_CLAUDE_5_5: ModelWeights = ModelWeights {
    input: 1.0,
    cache_read: 0.05,
    cache_write: 1.25,
    cache_write_1h: 2.0,
    output: 5.0,
    is_fallback: false,
};

pub const WEIGHTS_CLAUDE_FABLE_5: ModelWeights = ModelWeights {
    input: 1.0,
    cache_read: 0.025,
    cache_write: 1.25,
    cache_write_1h: 2.0,
    output: 5.0,
    is_fallback: false,
};

pub const FALLBACK_WEIGHTS: ModelWeights = ModelWeights {
    input: 1.0,
    cache_read: 0.10,
    cache_write: 1.25,
    cache_write_1h: 2.0,
    output: 6.0,
    is_fallback: true,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderPricingKind {
    Anthropic,
    OpenAi,
    Gemini,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsageBreakdown {
    pub fresh_input_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cache_write_1h_tokens: u64,
    pub output_tokens: u64,
}

/// Exact TokenEconomizer heuristic: `max(1, len(text) // 4)`.
pub fn approx_tokens(text: &str) -> u64 {
    let chars = text.chars().count() as u64;
    (chars / 4).max(1)
}

/// Strips OpenRouter-style `vendor/model:variant` prefixes/suffixes and normalizes dots to dashes.
pub fn normalize_model_id(raw_model: &str) -> String {
    let trimmed = raw_model.trim();
    let after_slash = trimmed.rsplit('/').next().unwrap_or(trimmed);
    let before_colon = after_slash.split(':').next().unwrap_or(after_slash);
    before_colon.to_ascii_lowercase().replace('.', "-")
}

/// Resolves exact cache-aware weights matching TokenEconomizer `pricing.py`.
pub fn resolve_model_weights(raw_model: &str) -> ModelWeights {
    let m = normalize_model_id(raw_model);

    if m.starts_with("claude-sonnet-5-5") || m.starts_with("claude-opus-5-5") {
        return WEIGHTS_CLAUDE_5_5;
    }
    if m.starts_with("claude-fable-5-") || m.starts_with("claude-mythos-5-") {
        return WEIGHTS_CLAUDE_FABLE_5;
    }
    if m.starts_with("claude-") {
        return WEIGHTS_CLAUDE;
    }
    if m.starts_with("gpt-5-3-codex") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.0971,
            cache_write: 0.0,
            cache_write_1h: 0.0,
            output: 8.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gpt-5-mini") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.08,
            cache_write: 0.0,
            cache_write_1h: 0.0,
            output: 8.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gpt-5-4-mini") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.0933,
            cache_write: 0.0,
            cache_write_1h: 0.0,
            output: 6.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gpt-5-4") || m.starts_with("gpt-5-5") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.10,
            cache_write: 0.0,
            cache_write_1h: 0.0,
            output: 6.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gpt-6-1") || m.starts_with("gpt-6-2") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.05,
            cache_write: 1.25,
            cache_write_1h: 2.0,
            output: 5.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gpt-6") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.10,
            cache_write: 1.25,
            cache_write_1h: 2.0,
            output: 5.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gpt-5") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.10,
            cache_write: 1.0,
            cache_write_1h: 1.0,
            output: 8.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gemini-2-5-pro") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.096,
            cache_write: 0.0,
            cache_write_1h: 0.0,
            output: 8.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gemini-3-5-flash-lite") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.10,
            cache_write: 0.0,
            cache_write_1h: 0.0,
            output: 8.333,
            is_fallback: false,
        };
    }
    if m.starts_with("gemini-4-") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.05,
            cache_write: 0.0,
            cache_write_1h: 0.0,
            output: 5.0,
            is_fallback: false,
        };
    }
    if m.starts_with("gemini-") {
        return ModelWeights {
            input: 1.0,
            cache_read: 0.10,
            cache_write: 0.0,
            cache_write_1h: 0.0,
            output: 6.0,
            is_fallback: false,
        };
    }

    FALLBACK_WEIGHTS
}

/// Normalizes provider usage differences (Anthropic `input_tokens` is fresh; OpenAI includes cached).
pub fn normalize_provider_usage(
    kind: ProviderPricingKind,
    reported_input: u64,
    cache_read: u64,
    cache_write: u64,
    cache_write_1h: u64,
    output: u64,
) -> TokenUsageBreakdown {
    let fresh = match kind {
        ProviderPricingKind::Anthropic => reported_input,
        ProviderPricingKind::OpenAi | ProviderPricingKind::Gemini => {
            reported_input.saturating_sub(cache_read.saturating_add(cache_write))
        }
    };
    TokenUsageBreakdown {
        fresh_input_tokens: fresh,
        cache_read_tokens: cache_read,
        cache_write_tokens: cache_write,
        cache_write_1h_tokens: cache_write_1h.min(cache_write),
        output_tokens: output,
    }
}

/// Exact TokenEconomizer effective fresh-input-equivalent token cost formula.
pub fn effective_tokens(usage: TokenUsageBreakdown, model: &str) -> f64 {
    let w = resolve_model_weights(model);
    let cw_1h = usage.cache_write_1h_tokens.min(usage.cache_write_tokens);
    let cw_5m = usage.cache_write_tokens.saturating_sub(cw_1h);
    (usage.fresh_input_tokens as f64) * w.input
        + (usage.cache_read_tokens as f64) * w.cache_read
        + (cw_5m as f64) * w.cache_write
        + (cw_1h as f64) * w.cache_write_1h
        + (usage.output_tokens as f64) * w.output
}

/// Computes tokens saved by prompt cache hits compared to paying 1.0x fresh input.
pub fn cache_saved_tokens(usage: TokenUsageBreakdown, model: &str) -> u64 {
    let w = resolve_model_weights(model);
    let savings_ratio = (w.input - w.cache_read).max(0.0);
    ((usage.cache_read_tokens as f64) * savings_ratio).round() as u64
}

/// Human-readable token formatter matching `accounting.fmt_tokens` with unit rollover guard.
pub fn fmt_tokens(n: f64) -> String {
    let units = [("", 1.0_f64, 0usize), ("k", 1e3, 1), ("M", 1e6, 1), ("B", 1e9, 1)];
    let mut idx = 0usize;
    for (i, &(_, div, _)) in units.iter().enumerate() {
        if n.abs() >= div {
            idx = i;
        }
    }
    while idx + 1 < units.len() {
        let (_, div, places) = units[idx];
        let scale = 10_f64.powi(places as i32);
        let rounded = ((n / div) * scale).round() / scale;
        if rounded.abs() >= 1000.0 {
            idx += 1;
        } else {
            break;
        }
    }
    let (suffix, div, places) = units[idx];
    format!("{:.*} {suffix}", places, n / div).trim().to_string()
}
