//! Time-limited safety override (expiring YOLO grants, 5-min renew grace window,
//! task-scoped sliding grants, approval-mode policy clamping, and person-only
//! exemption checks).
//!
//! Ported and 1:1 differentially verified against KiroCrew's `safety_override.py`,
//! `safety_override_grant.py`, `safety_override_permits.py`, `approval_mode_policy.py`,
//! `web_ask_rule.py`, and `person_ask.py`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 24 h hard ceiling for an ad-hoc or scoped grant (seconds).
pub const MAX_TTL_SECS: i64 = 86_400;
/// Shared default ad-hoc TTL across every surface (6 h).
pub const ADHOC_TTL_DEFAULT_SECS: i64 = 21_600;
/// 5-minute grace window after expiry allowing `renew()` to reactivate.
pub const RENEW_GRACE_SECS: f64 = 300.0;

pub const DECLARED_SOURCE: &str = "config";
pub const CLI_SOURCE: &str = "cli";
pub const POLICY_REVOKED_SOURCE: &str = "policy";
pub const NO_EXPIRY_TEXT: &str = "stays on until you stop Kiro Crew";

pub const KNOWN_APPROVAL_MODES: &[&str] = &["normal", "trust_reads", "trust", "yolo"];
pub const SESSION_TRUST_MODES: &[&str] = &["trust_reads", "trust"];
pub const APPROVE_FOR_ME_MODE: &str = "approve_for_me";

pub const AWS_FIRST_USE_TERM: &str = "aws_first_use";
pub const AWS_HELD_PHRASE: &str =
    "a person confirms each AWS account and role before an agent uses it";
pub const AWS_CARD_NOTICE: &str =
    "Auto-approve not applied: a person confirms the first use of an AWS account and role.";
pub const WEB_ASK_CARD_META_KEY: &str = "web_ask_rule";
pub const WEB_ORGANIZATION_TERM: &str = "organization";
pub const WEB_UNIDENTIFIED_TERM: &str = "unidentified";
pub const WEB_UNIDENTIFIED_PHRASE: &str = "the organization's policy asks before web fetch or web search, and this tool could not be identified";
pub const WEB_UNIDENTIFIED_CARD_NOTICE: &str = "Auto-approve not applied: your organization's policy asks before web fetch or web search, and this tool could not be identified.";

pub const STANDING_GRANT_FIELDS: &[&str] = &[
    "trust_grantable",
    "trust_command_grantable",
    "trust_base_grantable",
];

/// Security Event Log record emitted by safety override transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelAuditEntry {
    pub operation: String,
    pub outcome: String,
    pub resources: String,
    pub critical: bool,
}

/// Result of `SafetyOverride::activate` / `activate_declared` / `activate_scoped`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivationResult {
    pub active: bool,
    pub ttl: i64,
    pub source: String,
    pub activated_at_iso: String,
}

/// Result of `SafetyOverride::renew` / `renew_scoped`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenewResult {
    pub renewed: bool,
    pub ttl: i64,
    pub source: String,
    pub reason: String,
}

/// Point-in-time status snapshot of `SafetyOverride`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverrideStatus {
    pub active: bool,
    pub source: String,
    pub remaining_secs: i64,
    pub activation_count: i64,
    pub last_renewed_by: String,
    pub permanent: bool,
}

/// Dropped timed grant reported after a process restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DroppedGrant {
    pub source: String,
    pub remaining_secs: i64,
}

/// Dashboard copy descriptor for a dropped grant notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DroppedGrantNoteCopy {
    pub id: &'static str,
    pub source: String,
    pub amount: i64,
    pub unit_field: &'static str,
}

/// Governance policy knobs governing a `SafetyOverride` instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverridePolicy {
    pub yolo_permitted: bool,
    /// Enterprise `yolo_max_seconds` cap; `0` means uncapped.
    pub yolo_ttl_cap: i64,
    /// When true, critical SEL writes fail closed and refuse activations/renewals.
    pub audit_fails: bool,
}

impl Default for OverridePolicy {
    fn default() -> Self {
        Self {
            yolo_permitted: true,
            yolo_ttl_cap: 0,
            audit_fails: false,
        }
    }
}

/// Render an ad-hoc TTL for a user-facing message (`"6h"`, `"30min"`).
#[must_use]
pub fn fmt_grant_duration(secs: i64) -> String {
    if secs.rem_euclid(3600) == 0 {
        format!("{}h", secs.div_euclid(3600))
    } else {
        format!("{}min", secs.div_euclid(60))
    }
}

/// Describe the lifetime of a newly created grant.
#[must_use]
pub fn describe_new_grant(result_ttl: i64) -> String {
    if result_ttl <= 0 {
        NO_EXPIRY_TEXT.to_string()
    } else {
        format!("auto-expires in {}", fmt_grant_duration(result_ttl))
    }
}

/// One channel-neutral line telling the operator what timed grant was lost on restart.
#[must_use]
pub fn describe_dropped_grant(dropped: &DroppedGrant) -> String {
    let who = if dropped.source.is_empty() {
        "an earlier session"
    } else {
        dropped.source.as_str()
    };
    format!(
        "Auto-approve (YOLO) is OFF: the grant from {who} had {} left when Kiro Crew restarted. Grants live in memory only, so a restart ends them. Re-enable it if you still want it.",
        fmt_grant_duration(dropped.remaining_secs)
    )
}

/// Dashboard copy id and params for a dropped grant notice; `None` if source is empty.
#[must_use]
pub fn dropped_grant_note_copy(dropped: &DroppedGrant) -> Option<DroppedGrantNoteCopy> {
    if dropped.source.is_empty() {
        return None;
    }
    if dropped.remaining_secs.rem_euclid(3600) == 0 {
        Some(DroppedGrantNoteCopy {
            id: "auto_approve_dropped_hours",
            source: dropped.source.clone(),
            amount: dropped.remaining_secs.div_euclid(3600),
            unit_field: "hours",
        })
    } else {
        Some(DroppedGrantNoteCopy {
            id: "auto_approve_dropped_minutes",
            source: dropped.source.clone(),
            amount: dropped.remaining_secs.div_euclid(60),
            unit_field: "minutes",
        })
    }
}

/// Whether policy allows a declared permanent grant (false under any positive `yolo_max_seconds` cap).
#[must_use]
pub const fn declared_grant_permitted(
    yolo_ttl_cap: i64,
    permanent_member_permitted: bool,
) -> bool {
    yolo_ttl_cap == 0 && permanent_member_permitted
}

/// Whether policy allows an ad-hoc `until_shutdown` grant (false under any positive `yolo_max_seconds` cap).
#[must_use]
pub const fn until_shutdown_permitted(
    yolo_ttl_cap: i64,
    until_shutdown_member_permitted: bool,
) -> bool {
    yolo_ttl_cap == 0 && until_shutdown_member_permitted
}

/// Clamp a session approval mode down the ladder `("normal", "trust_reads", "trust")`.
#[must_use]
pub fn clamp_session_mode<'a>(mode: &str, denied: &[&str]) -> &'a str {
    let order = ["normal", "trust_reads", "trust"];
    let Some(idx) = order.iter().position(|&m| m == mode) else {
        return "normal";
    };
    for &candidate in order[..=idx].iter().rev() {
        if candidate == "normal" || !denied.contains(&candidate) {
            return candidate;
        }
    }
    "normal"
}

/// Whether a stored `approval_policy="auto"` grant may still be honoured.
/// CLI launch (`gateway --approval yolo`) grants apply to dashboard chats only, not stored auto.
#[must_use]
pub const fn stored_auto_permitted(
    trust_permitted: bool,
    yolo_active: bool,
    is_cli_launch: bool,
) -> bool {
    trust_permitted || (yolo_active && !is_cli_launch)
}

/// Input event for person-only exemption checks (`web_ask_rule` + `person_ask`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersonAskEvent {
    pub is_lts: bool,
    pub kas_builtin_ids: bool,
    pub harness_tool_id: String,
    pub kas_managed_ask: bool,
    pub asked_terms: Vec<String>,
    pub aws_first_use: bool,
}

/// Complete person-only exemption evaluation matching `person_ask.py` & `web_ask_rule.py`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonAskVerdict {
    /// Non-empty when only a person may approve this call (YOLO / Trust / Scoped MUST NOT auto-approve).
    pub term: String,
    pub held_phrases: Vec<String>,
    pub unattended_refusal: String,
    pub card_notice: String,
    pub aws_first_use_mark: bool,
    pub audit_reason: String,
    pub held_audit_reason: String,
    pub decline_text: String,
    pub decline_reason: String,
    pub headless_reason: String,
}

impl PersonAskVerdict {
    /// Returns true if auto-approval (YOLO, Trust, or Scoped grant) is exempted and a person must approve.
    #[must_use]
    pub fn requires_person(&self) -> bool {
        !self.term.is_empty()
    }
}

fn web_label(term: &str) -> &'static str {
    match term {
        "web_fetch" => "web fetch",
        "web_search" => "web search",
        _ => "this tool runs",
    }
}

/// Pure port of `web_ask_rule.needs_person`: returns the policy term requiring a human, or `""`.
#[must_use]
pub fn web_ask_needs_person(
    is_lts: bool,
    kas_builtin_ids: bool,
    harness_tool_id: &str,
    kas_managed_ask: bool,
    asked_terms: &[String],
) -> String {
    if !is_lts || !kas_builtin_ids {
        return String::new();
    }
    let term = match harness_tool_id {
        "web_fetch" => "web_fetch",
        "remote_web_search" => "web_search",
        _ => "",
    };
    if kas_managed_ask {
        return if term.is_empty() {
            WEB_ORGANIZATION_TERM
        } else {
            term
        }
        .to_string();
    }
    if term.is_empty() && !harness_tool_id.is_empty() {
        return String::new();
    }
    if asked_terms.is_empty() {
        return String::new();
    }
    if harness_tool_id.is_empty() {
        return WEB_UNIDENTIFIED_TERM.to_string();
    }
    if asked_terms.iter().any(|t| t == term) {
        term.to_string()
    } else {
        String::new()
    }
}

/// Strip standing-grant card fields in place when `term == "aws_first_use"`.
pub fn strip_standing_grants<V>(term: &str, card_meta: &mut BTreeMap<String, V>) {
    if term == AWS_FIRST_USE_TERM {
        for &field in STANDING_GRANT_FIELDS {
            card_meta.remove(field);
        }
    }
}

/// Evaluate whether a tool call requires a person's explicit approval (exempt from YOLO/Trust/Scoped).
#[must_use]
pub fn evaluate_person_only_exemption(event: &PersonAskEvent) -> PersonAskVerdict {
    let web_term = web_ask_needs_person(
        event.is_lts,
        event.kas_builtin_ids,
        &event.harness_tool_id,
        event.kas_managed_ask,
        &event.asked_terms,
    );
    let mut held_phrases: Vec<String> = if web_term.is_empty() {
        Vec::new()
    } else if web_term == WEB_UNIDENTIFIED_TERM {
        vec![WEB_UNIDENTIFIED_PHRASE.to_string()]
    } else {
        vec![format!(
            "the organization's policy asks before {}",
            web_label(&web_term)
        )]
    };
    let term = if !web_term.is_empty() {
        web_term
    } else if event.aws_first_use {
        AWS_FIRST_USE_TERM.to_string()
    } else {
        String::new()
    };
    if event.aws_first_use {
        held_phrases.push(AWS_HELD_PHRASE.to_string());
    }
    let unattended_refusal = if held_phrases.is_empty() {
        String::new()
    } else {
        format!(
            "{}, so a person must approve it, and this surface has no approver",
            held_phrases.join("; ")
        )
    };
    let card_notice = if term.is_empty() {
        String::new()
    } else if term == AWS_FIRST_USE_TERM {
        AWS_CARD_NOTICE.to_string()
    } else if term == WEB_UNIDENTIFIED_TERM {
        WEB_UNIDENTIFIED_CARD_NOTICE.to_string()
    } else {
        format!(
            "Auto-approve not applied: your organization's policy asks before {}.",
            web_label(&term)
        )
    };
    let aws_first_use_mark = term == AWS_FIRST_USE_TERM;
    let audit_reason = if term.is_empty() {
        String::new()
    } else if term == AWS_FIRST_USE_TERM {
        AWS_FIRST_USE_TERM.to_string()
    } else {
        "web_ask_rule".to_string()
    };
    let held_audit_reason = if term.is_empty() {
        "bot_limit_held".to_string()
    } else {
        audit_reason.clone()
    };
    let (decline_text, decline_reason) = if term.is_empty() {
        (String::new(), String::new())
    } else if term == AWS_FIRST_USE_TERM {
        (
            format!("{AWS_HELD_PHRASE}, so a person must approve it"),
            AWS_FIRST_USE_TERM.to_string(),
        )
    } else {
        (
            "the organization's policy asks before this tool, so a person must approve it"
                .to_string(),
            "web_ask_rule".to_string(),
        )
    };
    let headless_reason = if held_phrases.is_empty() {
        String::new()
    } else if held_phrases.iter().any(|p| p == AWS_HELD_PHRASE) {
        format!("{AWS_FIRST_USE_TERM}_headless")
    } else {
        "web_ask_rule_headless".to_string()
    };
    PersonAskVerdict {
        term,
        held_phrases,
        unattended_refusal,
        card_notice,
        aws_first_use_mark,
        audit_reason,
        held_audit_reason,
        decline_text,
        decline_reason,
        headless_reason,
    }
}

fn py_bool_str(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

/// Pure deterministic state machine matching `kiro_crew.safety_override.SafetyOverride`.
/// All time inputs (`now_mono`) are passed explicitly so callers and tests control the clock.
#[derive(Debug, Clone)]
pub struct SafetyOverride {
    active: bool,
    source: String,
    activated_at: f64,
    expires_at: f64,
    activation_count: i64,
    last_renewed_at: f64,
    last_renewed_by: String,
    permanent: bool,
    adhoc_ttl: i64,
    adhoc_until_shutdown: bool,
    off_epoch: i64,
    scoped: Vec<(String, f64, f64)>,
    policy: OverridePolicy,
    audit_log: Vec<SelAuditEntry>,
}

impl Default for SafetyOverride {
    fn default() -> Self {
        Self::new()
    }
}

impl SafetyOverride {
    #[must_use]
    pub fn new() -> Self {
        Self {
            active: false,
            source: String::new(),
            activated_at: 0.0,
            expires_at: 0.0,
            activation_count: 0,
            last_renewed_at: 0.0,
            last_renewed_by: String::new(),
            permanent: false,
            adhoc_ttl: ADHOC_TTL_DEFAULT_SECS,
            adhoc_until_shutdown: false,
            off_epoch: 0,
            scoped: Vec::new(),
            policy: OverridePolicy::default(),
            audit_log: Vec::new(),
        }
    }

    pub fn set_policy(&mut self, policy: OverridePolicy) {
        self.policy = policy;
    }

    #[must_use]
    pub const fn policy(&self) -> OverridePolicy {
        self.policy
    }

    pub fn set_adhoc_ttl(&mut self, secs: i64) {
        self.adhoc_ttl = secs.clamp(1, MAX_TTL_SECS);
    }

    #[must_use]
    pub const fn adhoc_ttl(&self) -> i64 {
        self.adhoc_ttl
    }

    pub fn set_adhoc_until_shutdown(&mut self, value: bool) {
        self.adhoc_until_shutdown = value;
    }

    #[must_use]
    pub const fn adhoc_until_shutdown(&self) -> bool {
        self.adhoc_until_shutdown
    }

    /// Drain recorded SEL audit entries produced since the last drain.
    pub fn take_audit_log(&mut self) -> Vec<SelAuditEntry> {
        std::mem::take(&mut self.audit_log)
    }

    #[must_use]
    pub fn audit_log(&self) -> &[SelAuditEntry] {
        &self.audit_log
    }

    #[must_use]
    pub const fn is_permanent(&self) -> bool {
        self.permanent && self.active
    }

    #[must_use]
    pub fn is_declared(&self) -> bool {
        self.active && self.source == DECLARED_SOURCE
    }

    #[must_use]
    pub fn is_cli_launch(&self) -> bool {
        self.source == CLI_SOURCE && (self.active || self.expires_at > 0.0)
    }

    #[must_use]
    pub const fn has_grant(&self) -> bool {
        self.active
    }

    #[must_use]
    pub fn has_any_grant(&self) -> bool {
        self.active || !self.scoped.is_empty()
    }

    #[must_use]
    pub fn grant_epoch(&self) -> i64 {
        let live = i64::from(self.active) | if self.scoped.is_empty() { 0 } else { 2 };
        (self.activation_count << 2) | live
    }

    #[must_use]
    pub const fn off_epoch(&self) -> i64 {
        self.off_epoch
    }

    fn capped(&self, ttl: i64) -> i64 {
        if self.policy.yolo_ttl_cap != 0 {
            ttl.min(self.policy.yolo_ttl_cap)
        } else {
            ttl
        }
    }

    fn bounded_cap(&self) -> i64 {
        if self.policy.yolo_ttl_cap != 0 {
            self.policy.yolo_ttl_cap.min(MAX_TTL_SECS)
        } else {
            0
        }
    }

    fn past_life_cap(&self, activated_at: f64, now_mono: f64) -> bool {
        self.policy.yolo_ttl_cap != 0 && now_mono >= activated_at + (self.policy.yolo_ttl_cap as f64)
    }

    fn log_sel(&mut self, operation: &str, outcome: &str, resources: &str, critical: bool) -> bool {
        if self.policy.audit_fails {
            return !critical;
        }
        self.audit_log.push(SelAuditEntry {
            operation: operation.to_string(),
            outcome: outcome.to_string(),
            resources: resources.to_string(),
            critical,
        });
        true
    }

    fn log_policy_refusal(&mut self, source: &str, scope: &str) {
        let sc = if scope.is_empty() { "session" } else { scope };
        self.log_sel(
            "safety_override:activate",
            "denied",
            &format!("source:{source}, scope:{sc}, reason:approval_modes_policy_denies_yolo"),
            false,
        );
    }

    fn commit_activation(
        &mut self,
        source: &str,
        mut ttl: i64,
        mut permanent: bool,
        now_mono: f64,
        activated_at_iso: &str,
    ) -> ActivationResult {
        if !self.policy.yolo_permitted {
            self.log_policy_refusal(source, "");
            return ActivationResult {
                active: false,
                ttl: 0,
                source: source.to_string(),
                activated_at_iso: String::new(),
            };
        }
        let cap = self.bounded_cap();
        if cap < 0 {
            self.log_policy_refusal(source, "");
            return ActivationResult {
                active: false,
                ttl: 0,
                source: source.to_string(),
                activated_at_iso: String::new(),
            };
        }
        if cap != 0 && (permanent || ttl <= 0 || ttl > cap) {
            permanent = false;
            ttl = cap;
        }
        let ttl_desc = if permanent {
            "permanent".to_string()
        } else {
            format!("{ttl}s")
        };
        let was_active = self.active;
        let prev_source = self.source.clone();
        let prev_remaining = if self.active && self.permanent {
            -1
        } else if self.active {
            ((self.expires_at - now_mono).trunc() as i64).max(0)
        } else {
            0
        };
        if !self.log_sel(
            "safety_override:activate",
            "enabled",
            &format!("source:{source}, ttl:{ttl_desc}"),
            true,
        ) {
            return ActivationResult {
                active: false,
                ttl: 0,
                source: source.to_string(),
                activated_at_iso: String::new(),
            };
        }
        if was_active {
            self.log_sel(
                "safety_override:reactivate",
                "enabled",
                &format!(
                    "prev_source:{prev_source}, prev_remaining:{prev_remaining}s, new_source:{source}, new_ttl:{ttl_desc}"
                ),
                false,
            );
        }
        self.active = true;
        self.source = source.to_string();
        self.permanent = permanent;
        self.activated_at = now_mono;
        self.expires_at = now_mono + (if ttl > 0 { ttl } else { MAX_TTL_SECS }) as f64;
        self.activation_count += 1;
        self.last_renewed_at = 0.0;
        self.last_renewed_by.clear();
        ActivationResult {
            active: true,
            ttl,
            source: source.to_string(),
            activated_at_iso: activated_at_iso.to_string(),
        }
    }

    /// Activate a TTL-bounded ad-hoc grant (or `until_shutdown` when configured & `ttl` is `None`).
    pub fn activate(
        &mut self,
        source: &str,
        ttl: Option<i64>,
        now_mono: f64,
        activated_at_iso: &str,
    ) -> ActivationResult {
        match ttl {
            None => {
                if self.adhoc_until_shutdown {
                    self.commit_activation(source, 0, true, now_mono, activated_at_iso)
                } else {
                    self.commit_activation(
                        source,
                        self.adhoc_ttl.min(MAX_TTL_SECS),
                        false,
                        now_mono,
                        activated_at_iso,
                    )
                }
            }
            Some(t) => {
                self.commit_activation(source, t.min(MAX_TTL_SECS), false, now_mono, activated_at_iso)
            }
        }
    }

    /// Activate a standing non-expiring operator-declared grant (clamped if `yolo_ttl_cap` is set).
    pub fn activate_declared(
        &mut self,
        source: &str,
        now_mono: f64,
        activated_at_iso: &str,
    ) -> ActivationResult {
        self.commit_activation(source, 0, true, now_mono, activated_at_iso)
    }

    /// Renew an active grant OR reactivate one that lapsed within the 5-minute grace window.
    pub fn renew(&mut self, source: &str, now_mono: f64) -> RenewResult {
        let renew_ttl = self.capped(self.adhoc_ttl.min(MAX_TTL_SECS));
        if self.active && self.permanent {
            return RenewResult {
                renewed: true,
                ttl: -1,
                source: source.to_string(),
                reason: String::new(),
            };
        }
        let currently_active = self.active && self.expires_at > now_mono;
        let in_grace = !currently_active
            && self.expires_at > 0.0
            && (now_mono - self.expires_at) <= RENEW_GRACE_SECS;
        if !(currently_active || in_grace) {
            self.log_sel(
                "safety_override:renew",
                "denied",
                "reason:not_active",
                false,
            );
            return RenewResult {
                renewed: false,
                ttl: 0,
                source: source.to_string(),
                reason: "not_active".to_string(),
            };
        }
        if !self.log_sel(
            "safety_override:renew",
            "renewed",
            &format!("source:{source}, new_ttl:{renew_ttl}s"),
            true,
        ) {
            return RenewResult {
                renewed: false,
                ttl: 0,
                source: source.to_string(),
                reason: "audit_failed".to_string(),
            };
        }
        if self.past_life_cap(self.activated_at, now_mono + 1.0) {
            self.log_sel(
                "safety_override:renew",
                "denied",
                "reason:ceiling_reached",
                false,
            );
            return RenewResult {
                renewed: false,
                ttl: 0,
                source: source.to_string(),
                reason: "ceiling_reached".to_string(),
            };
        }
        let mut ttl = self.capped(renew_ttl);
        if self.policy.yolo_ttl_cap != 0 {
            let cap_rem =
                (self.activated_at + (self.policy.yolo_ttl_cap as f64) - now_mono).trunc() as i64;
            ttl = ttl.min(cap_rem).max(0);
        }
        self.active = true;
        self.expires_at = now_mono + ttl as f64;
        self.last_renewed_at = now_mono;
        self.last_renewed_by = source.to_string();
        RenewResult {
            renewed: true,
            ttl,
            source: source.to_string(),
            reason: String::new(),
        }
    }

    /// Immediately deactivate the override and close the 5-minute renew grace window.
    pub fn deactivate(&mut self, source: &str, now_mono: f64) {
        self.off_epoch += 1;
        if !self.active && self.expires_at <= 0.0 {
            return;
        }
        let was_active = self.active && (self.permanent || self.expires_at > now_mono);
        let was_permanent = was_active && self.permanent;
        let prior_source = self.source.clone();
        let remaining = if was_permanent {
            -1
        } else if was_active {
            ((self.expires_at - now_mono).trunc() as i64).max(0)
        } else {
            0
        };
        self.active = false;
        self.permanent = false;
        self.expires_at = 0.0;
        self.log_sel(
            "safety_override:deactivate",
            "disabled",
            &format!(
                "source:{source}, was_active:{}, was_permanent:{}, remaining:{remaining}s, prior_source:{prior_source}",
                py_bool_str(was_active),
                py_bool_str(was_permanent)
            ),
            false,
        );
    }

    /// Return whether the global override is active right now, performing lazy expiry if lapsed.
    pub fn is_active(&mut self, now_mono: f64) -> bool {
        if !self.policy.yolo_permitted {
            return false;
        }
        if !self.active {
            return false;
        }
        if self.permanent || now_mono < self.expires_at {
            return true;
        }
        self.active = false;
        let expired_source = self.source.clone();
        self.log_sel(
            "safety_override:expired",
            "expired",
            &format!("source:{expired_source}"),
            false,
        );
        false
    }

    /// Whether a specific tool call may be auto-approved right now under the global override
    /// (respecting person-only exemptions!).
    pub fn may_auto_approve(&mut self, now_mono: f64, event: &PersonAskEvent) -> bool {
        if evaluate_person_only_exemption(event).requires_person() {
            return false;
        }
        self.is_active(now_mono)
    }

    /// Seconds remaining on the global grant (`0` if inactive, `-1` if permanent).
    pub fn remaining_secs(&mut self, now_mono: f64) -> i64 {
        self.is_active(now_mono);
        if !self.active {
            return 0;
        }
        if self.permanent {
            return -1;
        }
        ((self.expires_at - now_mono).trunc() as i64).max(0)
    }

    /// Describe the live grant's lifetime truthfully (`"off"`, `NO_EXPIRY_TEXT`, or `"<N>min remaining"`).
    pub fn describe_lifetime(&mut self, now_mono: f64) -> String {
        if !self.is_active(now_mono) {
            return "off".to_string();
        }
        if self.is_permanent() {
            return NO_EXPIRY_TEXT.to_string();
        }
        format!("{}min remaining", self.remaining_secs(now_mono).max(0) / 60)
    }

    /// Point-in-time status snapshot.
    pub fn status(&mut self, now_mono: f64) -> OverrideStatus {
        self.is_active(now_mono);
        let active = self.active && (self.permanent || self.expires_at > now_mono);
        let remaining_secs = if active {
            if self.permanent {
                -1
            } else {
                ((self.expires_at - now_mono).trunc() as i64).max(0)
            }
        } else {
            0
        };
        OverrideStatus {
            active,
            source: self.source.clone(),
            remaining_secs,
            activation_count: self.activation_count,
            last_renewed_by: self.last_renewed_by.clone(),
            permanent: self.permanent && active,
        }
    }

    /// Clamp every live global and scoped grant to end within `cap` seconds of activation.
    /// Returns `true` when the session-wide grant is already past the cap.
    pub fn clamp_to_cap(&mut self, cap: i64, now_mono: f64) -> bool {
        if cap <= 0 {
            return false;
        }
        let c = cap.min(MAX_TTL_SECS) as f64;
        let mut past = false;
        if self.active {
            let limit = self.activated_at + c;
            if self.permanent || self.expires_at > limit {
                self.permanent = false;
                self.expires_at = limit;
            }
            past = limit <= now_mono;
        }
        for (_, started, ends) in &mut self.scoped {
            if *ends > *started + c {
                *ends = *started + c;
            }
        }
        past
    }

    /// Destroy all scoped and session-wide grants due to a policy deny; returns whether a session-wide grant existed.
    pub fn revoke_for_policy(&mut self, now_mono: f64) -> bool {
        let had = self.active;
        let scopes: Vec<String> = self.scoped.iter().map(|(k, _, _)| k.clone()).collect();
        for scope in scopes {
            self.deactivate_scope(&scope);
        }
        if had {
            self.deactivate(POLICY_REVOKED_SOURCE, now_mono);
        }
        had
    }

    /// Activate a narrow, TTL-bounded task-scoped grant.
    pub fn activate_scoped(
        &mut self,
        scope: &str,
        source: &str,
        ttl: Option<i64>,
        now_mono: f64,
        activated_at_iso: &str,
    ) -> ActivationResult {
        let t = self.capped(ttl.unwrap_or(self.adhoc_ttl).min(MAX_TTL_SECS));
        if !self.policy.yolo_permitted {
            self.log_policy_refusal(source, scope);
            return ActivationResult {
                active: false,
                ttl: 0,
                source: source.to_string(),
                activated_at_iso: String::new(),
            };
        }
        if !self.log_sel(
            "safety_override:activate_scoped",
            "enabled",
            &format!("scope:{scope}, source:{source}, ttl:{t}s"),
            true,
        ) {
            return ActivationResult {
                active: false,
                ttl: 0,
                source: source.to_string(),
                activated_at_iso: String::new(),
            };
        }
        if let Some(slot) = self.scoped.iter_mut().find(|(k, _, _)| k == scope) {
            slot.1 = now_mono;
            slot.2 = now_mono + t as f64;
        } else {
            self.scoped
                .push((scope.to_string(), now_mono, now_mono + t as f64));
        }
        ActivationResult {
            active: true,
            ttl: t,
            source: source.to_string(),
            activated_at_iso: activated_at_iso.to_string(),
        }
    }

    /// Slide a task-scoped grant's expiry forward on activity, bounded by the 24h/policy ceiling.
    pub fn renew_scoped(
        &mut self,
        scope: &str,
        source: &str,
        ttl: Option<i64>,
        now_mono: f64,
    ) -> RenewResult {
        if !self.policy.yolo_permitted {
            return RenewResult {
                renewed: false,
                ttl: 0,
                source: source.to_string(),
                reason: "not_active".to_string(),
            };
        }
        let t = ttl.unwrap_or(self.adhoc_ttl).min(MAX_TTL_SECS) as f64;
        let cap_lim = if self.policy.yolo_ttl_cap != 0 {
            self.policy.yolo_ttl_cap.min(MAX_TTL_SECS)
        } else {
            MAX_TTL_SECS
        } as f64;
        let Some((_, started, ends)) = self.scoped.iter_mut().find(|(k, _, _)| k == scope) else {
            return RenewResult {
                renewed: false,
                ttl: 0,
                source: source.to_string(),
                reason: "not_active".to_string(),
            };
        };
        let ceiling = *started + cap_lim;
        if now_mono >= ceiling {
            return RenewResult {
                renewed: false,
                ttl: 0,
                source: source.to_string(),
                reason: "ceiling_reached".to_string(),
            };
        }
        let new_expiry = (now_mono + t).min(ceiling);
        *ends = new_expiry;
        let rem = ((new_expiry - now_mono).trunc() as i64).max(0);
        RenewResult {
            renewed: true,
            ttl: rem,
            source: source.to_string(),
            reason: String::new(),
        }
    }

    /// Return whether `scope` has a live grant, expiring and logging SEL if lapsed.
    pub fn is_scope_active(&mut self, scope: &str, now_mono: f64) -> bool {
        if !self.policy.yolo_permitted {
            return false;
        }
        let Some(pos) = self.scoped.iter().position(|(k, _, _)| k == scope) else {
            return false;
        };
        if now_mono < self.scoped[pos].2 {
            return true;
        }
        self.scoped.remove(pos);
        self.log_sel(
            "safety_override:scope_expired",
            "expired",
            &format!("scope:{scope}"),
            false,
        );
        false
    }

    /// Revoke a scoped grant immediately.
    pub fn deactivate_scope(&mut self, scope: &str) {
        if let Some(pos) = self.scoped.iter().position(|(k, _, _)| k == scope) {
            self.scoped.remove(pos);
            self.log_sel(
                "safety_override:deactivate_scope",
                "disabled",
                &format!("scope:{scope}"),
                false,
            );
        }
    }

    /// Pure read of seconds remaining on a scoped grant (does not expire or log SEL).
    #[must_use]
    pub fn scope_remaining_secs(&self, scope: &str, now_mono: f64) -> i64 {
        let Some((_, _, ends)) = self.scoped.iter().find(|(k, _, _)| k == scope) else {
            return 0;
        };
        ((ends - now_mono).trunc() as i64).max(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiring_yolo_grant_and_five_minute_renew_grace_window() {
        let mut so = SafetyOverride::new();
        let act = so.activate("dashboard", Some(600), 1000.0, "2026-01-01T00:00:00Z");
        assert!(act.active);
        assert_eq!(act.ttl, 600);
        assert!(so.is_active(1599.0));
        assert_eq!(so.remaining_secs(1500.0), 100);

        // Lazy expiry at t=1600
        assert!(!so.is_active(1600.0));
        // Inside 5-min grace window (t=1900 -> 300s after expiry)
        let r1 = so.renew("slack", 1900.0);
        assert!(r1.renewed);
        assert_eq!(r1.ttl, ADHOC_TTL_DEFAULT_SECS);
        assert!(so.is_active(1901.0));

        // After expiry + 301s (past 5-min grace window) -> refused
        let expiry = 1900.0 + ADHOC_TTL_DEFAULT_SECS as f64;
        assert!(!so.is_active(expiry));
        let r2 = so.renew("slack", expiry + 301.0);
        assert!(!r2.renewed);
        assert_eq!(r2.reason, "not_active");

        // Explicit deactivate closes the renew grace window immediately
        so.activate("slack", Some(100), 30_000.0, "2026-01-01T08:00:00Z");
        assert!(!so.is_active(30_150.0));
        so.deactivate("dashboard", 30_150.0);
        let r3 = so.renew("dashboard", 30_160.0);
        assert!(!r3.renewed);
        assert_eq!(r3.reason, "not_active");
    }

    #[test]
    fn person_only_exemption_blocks_yolo_auto_approve() {
        let mut so = SafetyOverride::new();
        so.activate_declared(DECLARED_SOURCE, 100.0, "2026-01-01T00:00:00Z");
        assert!(so.is_permanent());
        assert!(so.is_declared());

        // Ordinary read tool -> auto-approved under YOLO
        let ordinary = PersonAskEvent {
            is_lts: true,
            kas_builtin_ids: true,
            harness_tool_id: "read_file".into(),
            kas_managed_ask: false,
            asked_terms: vec!["web_fetch".into()],
            aws_first_use: false,
        };
        assert!(so.may_auto_approve(105.0, &ordinary));

        // Org ask rule on web_search -> person-only exemption!
        let web_search = PersonAskEvent {
            is_lts: true,
            kas_builtin_ids: true,
            harness_tool_id: "remote_web_search".into(),
            kas_managed_ask: false,
            asked_terms: vec!["web_search".into()],
            aws_first_use: false,
        };
        assert!(!so.may_auto_approve(105.0, &web_search));
        let verdict = evaluate_person_only_exemption(&web_search);
        assert_eq!(verdict.term, "web_search");
        assert_eq!(verdict.audit_reason, "web_ask_rule");

        // First-use AWS tool -> person-only exemption & strips standing grant offers
        let aws = PersonAskEvent {
            aws_first_use: true,
            ..Default::default()
        };
        assert!(!so.may_auto_approve(105.0, &aws));
        let aws_verdict = evaluate_person_only_exemption(&aws);
        assert_eq!(aws_verdict.term, AWS_FIRST_USE_TERM);
        assert!(aws_verdict.aws_first_use_mark);
        let mut meta = BTreeMap::from([
            ("trust_grantable".to_string(), "1"),
            ("keep".to_string(), "yes"),
        ]);
        strip_standing_grants(&aws_verdict.term, &mut meta);
        assert!(!meta.contains_key("trust_grantable"));
        assert_eq!(meta.get("keep"), Some(&"yes"));
    }

    #[test]
    fn scoped_grants_policy_cap_and_formatting_parity() {
        assert_eq!(fmt_grant_duration(21_600), "6h");
        assert_eq!(fmt_grant_duration(1800), "30min");
        assert_eq!(describe_new_grant(0), NO_EXPIRY_TEXT);
        assert_eq!(describe_new_grant(3600), "auto-expires in 1h");
        assert_eq!(clamp_session_mode("trust", &["trust"]), "trust_reads");
        assert_eq!(
            clamp_session_mode("trust", &["trust", "trust_reads"]),
            "normal"
        );
        assert!(!stored_auto_permitted(false, true, true));
        assert!(stored_auto_permitted(false, true, false));

        let mut so = SafetyOverride::new();
        so.set_policy(OverridePolicy {
            yolo_permitted: true,
            yolo_ttl_cap: 3600,
            audit_fails: false,
        });
        let declared = so.activate_declared(DECLARED_SOURCE, 1000.0, "2026-01-01T00:00:00Z");
        assert!(declared.active);
        assert_eq!(declared.ttl, 3600);
        assert!(!so.is_permanent());
        // Renew past life cap is refused
        let r = so.renew("dashboard", 4599.0);
        assert!(!r.renewed);
        assert_eq!(r.reason, "ceiling_reached");

        let sc = so.activate_scoped("run-1", "task", Some(1000), 1000.0, "2026-01-01T00:00:00Z");
        assert!(sc.active);
        assert!(so.is_scope_active("run-1", 1500.0));
        let sr = so.renew_scoped("run-1", "task", Some(5000), 2000.0);
        assert!(sr.renewed);
        assert_eq!(sr.ttl, 2600); // clamped to started(1000) + cap(3600) - now(2000)
        assert!(so.revoke_for_policy(2100.0));
        assert!(!so.has_any_grant());
    }
}
