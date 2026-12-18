//! Pure-Rust port of KiroCrew 0.16.0's Bot identity, stable key, Soul layer,
//! permanent rules, and system-prompt composition (`members_parts/member_space.py`,
//! `members_parts/prompt_layers.py`, `dashboard/handlers/members_soul.py`).

#![forbid(unsafe_code)]

use std::collections::HashSet;

use sha2::{Digest, Sha256};

/// Hard caps matching KiroCrew 0.16.0 `members_parts/member_space.py`.
pub const MEMBER_NAME_MAX_CHARS: usize = 120;
pub const MEMBER_SOUL_MAX_CHARS: usize = 4000;
pub const MEMBER_RULES_MAX_CHARS: usize = 4000;
pub const MEMBER_BRIEFING_MAX_CHARS: usize = 4000;
pub const MEMBER_BRIEFING_TRUNCATION_MARKER: &str = "\n[... briefing truncated at cap — prune it]";

const CREW_ID_BASE_MAX_CHARS: usize = 56;
const CREW_ID_SUFFIX_ATTEMPTS: usize = 99;

/// Validates a Bot display name per KiroCrew 0.16.0 `validate_member_name`.
pub fn validate_bot_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Bot name must not be empty".to_string());
    }
    if trimmed.chars().count() > MEMBER_NAME_MAX_CHARS {
        return Err(format!(
            "Bot name must be at most {MEMBER_NAME_MAX_CHARS} characters"
        ));
    }
    if trimmed.contains('\n') || trimmed.contains('\r') || trimmed.contains('\t') {
        return Err("Bot name must not contain line breaks or tabs".to_string());
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'))
    {
        return Err("Bot name must not contain hidden or control characters".to_string());
    }
    if trimmed.chars().all(|c| c == '.') {
        return Err("Bot name must not consist only of periods".to_string());
    }
    Ok(trimmed.to_string())
}

/// Validates a Bot's Soul payload per KiroCrew 0.16.0 `write_member_soul`:
/// - refuses text over 4,000 chars loudly (never truncates)
/// - empty/whitespace Soul clears the voice/reply-style override toggle too.
pub fn validate_bot_soul(text: &str, use_soul_reply_style: bool) -> Result<(String, bool), String> {
    let char_len = text.chars().count();
    if char_len > MEMBER_SOUL_MAX_CHARS {
        return Err(format!(
            "Soul exceeds {MEMBER_SOUL_MAX_CHARS} characters ({char_len})"
        ));
    }
    let cleaned = text.trim().to_string();
    if cleaned.is_empty() {
        Ok((String::new(), false))
    } else {
        Ok((cleaned, use_soul_reply_style))
    }
}

/// Validates a Bot's permanent rules text (hard-capped at 4,000 chars, never truncated).
pub fn validate_bot_rules(text: &str) -> Result<String, String> {
    let char_len = text.chars().count();
    if char_len > MEMBER_RULES_MAX_CHARS {
        return Err(format!(
            "Permanent rules exceed {MEMBER_RULES_MAX_CHARS} characters ({char_len})"
        ));
    }
    Ok(text.trim().to_string())
}

/// Caps a Bot's self-maintained briefing with KiroCrew's visible truncation marker.
pub fn cap_bot_briefing(text: &str) -> String {
    if text.chars().count() <= MEMBER_BRIEFING_MAX_CHARS {
        text.to_string()
    } else {
        let mut head: String = text.chars().take(MEMBER_BRIEFING_MAX_CHARS).collect();
        head.push_str(MEMBER_BRIEFING_TRUNCATION_MARKER);
        head
    }
}

fn slugify_ascii(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn slug_hash_fallback(name: &str, prefix: &str) -> String {
    let digest = Sha256::digest(name.as_bytes());
    let hex_str = hex::encode(digest);
    format!("{prefix}-{}", &hex_str[..12])
}

/// Derives a deterministic, URL/storage-safe stable `bot_key` that survives renames
/// forever (matching KiroCrew 0.16.0 `crew_id_for_display_name`).
pub fn derive_stable_bot_key(display_name: &str, taken: &HashSet<String>) -> String {
    let raw_slug = slugify_ascii(display_name);
    let trimmed: String = raw_slug
        .chars()
        .take(CREW_ID_BASE_MAX_CHARS)
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let base = if trimmed.is_empty() {
        slug_hash_fallback(display_name, "bot")
    } else {
        trimmed
    };
    for n in 1..=CREW_ID_SUFFIX_ATTEMPTS {
        let candidate = if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    slug_hash_fallback(&format!("{display_name}:{}", taken.len()), "bot")
}

/// All inputs required to assemble a Bot's layered system prompt per KiroCrew 0.16.0
/// precedence: Permanent Rules (user boundary) > Soul & Voice > Goals > Memories > Connectors & Skills > Briefing.
#[derive(Debug, Clone, Default)]
pub struct BotPromptLayers {
    pub bot_name: String,
    pub bot_key: String,
    pub description: String,
    pub soul_markdown: String,
    pub use_soul_reply_style: bool,
    pub permanent_rules: String,
    pub system_instructions: String,
    pub briefing: String,
    pub pinned_memories: Vec<(String, String)>,
    pub recalled_memories: Vec<(String, String)>,
    pub goals_lines: Vec<String>,
    pub bound_connectors: Vec<(String, String)>,
    pub installed_skills: Vec<(String, String)>,
}

/// Composes the structured Bot system prompt injected into every Bot session turn.
pub fn compose_bot_system_prompt(layers: &BotPromptLayers) -> String {
    let mut sections: Vec<String> = Vec::new();

    sections.push(format!(
        "# Active Bot Identity\nYou are **{}** (stable key: `{}`).{}",
        layers.bot_name,
        layers.bot_key,
        if layers.description.trim().is_empty() {
            String::new()
        } else {
            format!("\nRole: {}", layers.description.trim())
        }
    ));

    // Layer 1: Owner-defined permanent rules (highest precedence safety boundary)
    if !layers.permanent_rules.trim().is_empty() {
        sections.push(format!(
            "## Permanent Rules (Owner Safety Boundary — Highest Precedence)\n{}",
            layers.permanent_rules.trim()
        ));
    }

    // Layer 2: Bot Soul & voice override
    if !layers.soul_markdown.trim().is_empty() {
        let voice_note = if layers.use_soul_reply_style {
            "\n*(Voice override active: follow this Soul's tone, cadence, and reply style instead of the global default reply style.)*"
        } else {
            ""
        };
        sections.push(format!(
            "## Bot Soul{voice_note}\n{}",
            layers.soul_markdown.trim()
        ));
    }

    if !layers.system_instructions.trim().is_empty() {
        sections.push(format!(
            "## Operating Instructions\n{}",
            layers.system_instructions.trim()
        ));
    }

    // Layer 3: Active Goals & Key Results
    if !layers.goals_lines.is_empty() {
        sections.push(format!(
            "## Active Goals & Key Results\n{}",
            layers
                .goals_lines
                .iter()
                .map(|g| format!("- {g}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }

    // Layer 4: Bot-Scoped Memories (Pinned + Recalled)
    if !layers.pinned_memories.is_empty() || !layers.recalled_memories.is_empty() {
        let mut lines = Vec::new();
        for (topic, content) in &layers.pinned_memories {
            lines.push(format!("- [PINNED · {topic}] {content}"));
        }
        for (topic, content) in &layers.recalled_memories {
            lines.push(format!("- [{topic}] {content}"));
        }
        sections.push(format!(
            "## Bot Memory (Scoped to {})\n{}",
            layers.bot_name,
            lines.join("\n")
        ));
    }

    // Layer 5: Bound App Connectors & Grok Marketplace Plugin Skills
    if !layers.bound_connectors.is_empty() {
        let list = layers
            .bound_connectors
            .iter()
            .map(|(id, name)| format!("- **{name}** (`{id}`)"))
            .collect::<Vec<_>>()
            .join("\n");
        sections.push(format!(
            "## Bound App Connectors\nYou are authorized to use these connected apps/tools (subject to AndroidCode's 4-level Risk Policy, Turn Taint Guard, and Hard OTP Blocker):\n{list}"
        ));
    }

    if !layers.installed_skills.is_empty() {
        let list = layers
            .installed_skills
            .iter()
            .map(|(name, desc)| format!("- **{name}**: {desc}"))
            .collect::<Vec<_>>()
            .join("\n");
        sections.push(format!(
            "## Installed Marketplace Plugins & Skills\n{list}"
        ));
    }

    // Layer 6: Self-maintained briefing (capped cleanly)
    if !layers.briefing.trim().is_empty() {
        sections.push(format!(
            "## Working Briefing\n{}",
            cap_bot_briefing(layers.briefing.trim())
        ));
    }

    // Layer 7: Real Interactive Chat Forms & Rich Result Cards
    sections.push(
        "## Interactive Chat Forms & Rich Cards\n\
You can render genuine, interactive UI cards directly inside this chat whenever they help the user decide, approve, enter sensitive/structured info, or inspect structured results:\n\
- **Questions / Multi-step choices**: call `bot_ask_user_card` (or emit ```` ```form:question ```` with `steps: [{ question, multiSelect, allowCustom, options: [{ label, description }] }]`).\n\
- **Action Approval**: call `bot_request_input_form` with `kind=\"approval\"` (or emit ```` ```form:approval ```` with `title`, `description`, `toolName`, `connectorId`, `details`).\n\
- **Masked API Secret Vault & Bank Card Vault**: call `bot_request_input_form` with `kind=\"secret\"` (`form:secret`) or `kind=\"bank_card\"` (`form:bank_card`) — stored write-only in biometric Android Keystore and never shown to you in plaintext.\n\
- **Structured Input (Login / OTP / Address / Custom fields)**: call `bot_request_input_form` with `kind=\"login\"|\"otp\"|\"address\"|\"form\"` (`form:fields`).\n\
- **Editable Email & X Drafts (Post / Reply / X Chat DM)**: call `bot_emit_rich_card` with `card_type=\"email_draft\"` or `\"x_draft\"` (`mode`: `\"post\"|\"reply\"|\"dm\"`, `replyTo`, `to`, `body`).\n\
- **Rich Result Cards**: call `bot_emit_rich_card` with `card_type`: `\"weather\"` (hourly + 5-day bars), `\"places\"`, `\"products\"`, `\"x_post\"`, `\"flight\"`, `\"hotel\"`, `\"car_rental\"`, `\"restaurant\"` (tappable time slots), `\"cart\"` / `\"order\"` (itemized with Checkout & Cancel), `\"call\"`, `\"chart\"` (bar/line/donut SVG), `\"diagram\"` (nodes/edges or Mermaid flowchart), `\"video\"`, or `\"file\"` (inline preview + download).\n\
Always include the returned `embedFormBlock` / `embedCardBlock` verbatim in your reply so the interactive UI renders cleanly."
            .to_string(),
    );

    sections.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_bot_key_handles_unicode_and_collisions() {
        let mut taken = HashSet::new();
        let k1 = derive_stable_bot_key("Chief of Staff", &taken);
        assert_eq!(k1, "chief-of-staff");
        taken.insert(k1);
        let k2 = derive_stable_bot_key("Chief of Staff", &taken);
        assert_eq!(k2, "chief-of-staff-2");

        let vn = derive_stable_bot_key("Nghiên cứu dự án 🚀", &taken);
        assert!(!vn.is_empty());
        let cjk = derive_stable_bot_key("研究助手", &taken);
        assert!(cjk.starts_with("bot-"));
    }

    #[test]
    fn soul_validation_enforces_4000_cap_and_empty_voice_reset() {
        assert_eq!(validate_bot_soul("   ", true).unwrap(), (String::new(), false));
        assert_eq!(
            validate_bot_soul("Direct and concise.", true).unwrap(),
            ("Direct and concise.".to_string(), true)
        );
        let too_long = "a".repeat(MEMBER_SOUL_MAX_CHARS + 1);
        assert!(validate_bot_soul(&too_long, true).is_err());
    }

    #[test]
    fn prompt_composition_preserves_kirocrew_layer_precedence() {
        let prompt = compose_bot_system_prompt(&BotPromptLayers {
            bot_name: "Inbox Bot".to_string(),
            bot_key: "inbox-bot".to_string(),
            description: "Triages Gmail and Calendar".to_string(),
            soul_markdown: "Speak concisely in bullet points.".to_string(),
            use_soul_reply_style: true,
            permanent_rules: "Never send email without user confirmation.".to_string(),
            bound_connectors: vec![("google.gmail".to_string(), "Gmail".to_string())],
            ..Default::default()
        });
        let rules_pos = prompt.find("Permanent Rules").unwrap();
        let soul_pos = prompt.find("Bot Soul").unwrap();
        let conn_pos = prompt.find("Bound App Connectors").unwrap();
        assert!(rules_pos < soul_pos && soul_pos < conn_pos);
        assert!(prompt.contains("Voice override active"));
    }
}
