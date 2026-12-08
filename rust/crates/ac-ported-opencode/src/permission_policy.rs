//! Pure-Rust port of OpenCode composable permission policy, wildcard matcher,
//! and managed configuration policy evaluation.
//!
//! Covers:
//! - [`wildcard_match`]: POSIX/Windows path-normalized glob matching (`*`, `?`,
//!   optional trailing ` *` argument suffix, dotAll, configurable case-sensitivity)
//! - [`Policy`]: composable permission policy separating `override` (ordered
//!   last-match-wins layers: defaults -> agent -> session) from `fallback`
//!   (ask-settling layers such as saved approvals that never override `deny`/`allow`)
//! - Sound abstract analysis: [`reachable_effects`], [`is_action_denied`],
//!   [`has_deny`], [`relevant`], [`scoped_rules`]
//! - Managed policy evaluation: [`managed_decision`], [`managed_tool_policy`],
//!   [`managed_save_denied`]

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Actions whose resources are file paths.
pub const PATH_ACTIONS: &[&str] = &["external_directory", "read", "edit"];

/// Actions only an allow rule naming them explicitly grants.
/// A blanket allow such as `action: "*"` asks for them instead; a deny or ask
/// by any pattern still applies.
pub const EXPLICIT_ACTIONS: &[&str] = &["artifact_publish"];

/// Effect of a single permission rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionEffect {
    Allow,
    Ask,
    Deny,
}

/// A single permission rule matching `(action, resource)` to an effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRule {
    pub action: String,
    pub resource: String,
    pub effect: PermissionEffect,
}

impl PermissionRule {
    pub fn new(
        action: impl Into<String>,
        resource: impl Into<String>,
        effect: PermissionEffect,
    ) -> Self {
        Self {
            action: action.into(),
            resource: resource.into(),
            effect,
        }
    }
}

/// Evaluation options controlling case-sensitivity across local, macOS/Windows,
/// workspace sandbox, and paired-machine paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvaluateOptions {
    /// Override whether unprefixed and `local:` file paths ignore case.
    pub case_insensitive: Option<bool>,
    /// Per-machine case-sensitivity flags when known from remote workers.
    pub machine_case_insensitive: BTreeMap<String, bool>,
    /// Whether the host platform behaves like Windows (`process.platform === "win32"`).
    pub platform_is_win32: bool,
    /// Whether the host platform behaves like macOS (`process.platform === "darwin"`).
    pub platform_is_darwin: bool,
}

impl EvaluateOptions {
    /// Options matching POSIX Linux/Android hosts (case-sensitive by default).
    pub fn posix() -> Self {
        Self::default()
    }

    /// Options matching Windows hosts (case-insensitive by default).
    pub fn windows() -> Self {
        Self {
            platform_is_win32: true,
            ..Self::default()
        }
    }

    /// Options matching macOS hosts (path actions case-insensitive by default).
    pub fn darwin() -> Self {
        Self {
            platform_is_darwin: true,
            ..Self::default()
        }
    }

    /// Options matching the current compile target.
    pub fn current_platform() -> Self {
        Self {
            platform_is_win32: cfg!(windows),
            platform_is_darwin: cfg!(target_os = "macos"),
            ..Self::default()
        }
    }
}

/// Composable permission policy separating last-match-wins overrides from
/// ask-settling fallbacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag", rename_all = "lowercase")]
pub enum Policy {
    Rules {
        rules: Vec<PermissionRule>,
    },
    Override {
        base: Box<Policy>,
        next: Vec<PermissionRule>,
    },
    Fallback {
        base: Box<Policy>,
        secondary: Box<Policy>,
    },
}

impl Default for Policy {
    fn default() -> Self {
        Self::empty()
    }
}

impl Policy {
    /// Empty policy (defaults every evaluation to `ask`).
    pub fn empty() -> Self {
        Self::Rules { rules: Vec::new() }
    }

    /// True if this policy contains no rules.
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Rules { rules } if rules.is_empty())
    }

    /// Constructs a policy from one or more ordered rulesets.
    pub fn from_rules(rules: Vec<PermissionRule>) -> Self {
        Self::Rules { rules }
    }

    /// Layers a last-match-wins ruleset on top of `self`.
    pub fn override_with(self, next: Vec<PermissionRule>) -> Self {
        if next.is_empty() {
            return self;
        }
        match self {
            Self::Rules { mut rules } => {
                rules.extend(next);
                Self::Rules { rules }
            }
            base => Self::Override {
                base: Box::new(base),
                next,
            },
        }
    }

    /// Settles `ask` results from `self` using `secondary`; `deny` and `allow`
    /// from `self` are preserved unchanged.
    pub fn fallback(self, secondary: Policy) -> Self {
        if self.is_empty() {
            return secondary;
        }
        if secondary.is_empty() {
            return self;
        }
        Self::Fallback {
            base: Box::new(self),
            secondary: Box::new(secondary),
        }
    }
}

/// Glob matcher with OpenCode `Wildcard.match` semantics:
/// - Normalizes `\` to `/` in both `input` and `pattern`.
/// - `*` matches zero or more of any character (including `\n`, dotAll).
/// - `?` matches any single character (including `\n`).
/// - A trailing ` *` makes the trailing space + argument suffix optional,
///   so `"git status *"` matches both `"git status"` and `"git status --short"`
///   while rejecting `"git statusx"`.
/// - Linear/polynomial worst-case DP (ReDoS-free).
pub fn wildcard_match(input: &str, pattern: &str, ignore_case: bool) -> bool {
    let norm_input = input.replace('\\', "/");
    let norm_pattern = pattern.replace('\\', "/");

    if let Some(prefix) = norm_pattern.strip_suffix(" *")
        && glob_match(&norm_input, prefix, ignore_case)
    {
        return true;
    }
    glob_match(&norm_input, &norm_pattern, ignore_case)
}

fn char_eq(a: char, b: char, ignore_case: bool) -> bool {
    if !ignore_case {
        return a == b;
    }
    if a == b {
        return true;
    }
    // Simple case folding matching JS RegExp `/i` without Unicode full multi-char expansion.
    (a.is_ascii() && b.is_ascii() && a.eq_ignore_ascii_case(&b))
        || (!a.is_ascii() && !b.is_ascii() && a.to_lowercase().eq(b.to_lowercase()))
}

fn glob_match(text: &str, pattern: &str, ignore_case: bool) -> bool {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti: usize = 0;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || (p[pi] != '*' && char_eq(t[ti], p[pi], ignore_case))) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            star_ti += 1;
            ti = star_ti;
            pi = sp + 1;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn is_machine_name(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || bytes.len() > 63 || s == "local" {
        return false;
    }
    bytes[0].is_ascii_lowercase()
        && bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_workspace_id(s: &str) -> bool {
    match s.strip_prefix("wrk_") {
        Some(rest) if !rest.is_empty() => rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        _ => false,
    }
}

fn is_windows_rest(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
    {
        return true;
    }
    s.starts_with("//") || s.starts_with("\\\\")
}

fn is_machine_rest(s: &str) -> bool {
    if s == "*" {
        return true;
    }
    if s.starts_with('/') && !s.starts_with("//") {
        return true;
    }
    if s.starts_with('~') || s.starts_with('\\') {
        return true;
    }
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
}

/// Determines whether permission matching for `(action, resource)` ignores case.
pub fn ignores_case(action: &str, resource: Option<&str>, options: &EvaluateOptions) -> bool {
    if !PATH_ACTIONS.contains(&action) {
        return options.platform_is_win32;
    }
    if let Some(res) = resource {
        if is_windows_rest(res) {
            return true;
        }
        if let Some(colon) = res.find(':')
            && colon > 1
        {
            let prefix = &res[..colon];
            let rest = &res[colon + 1..];
            if (prefix == "local" || is_machine_name(prefix) || is_workspace_id(prefix))
                && is_windows_rest(rest)
            {
                return true;
            }
            if is_workspace_id(prefix) {
                return false;
            }
            if is_machine_name(prefix) && is_machine_rest(rest) {
                if let Some(&flag) = options.machine_case_insensitive.get(prefix) {
                    return flag;
                }
                if let Some(flag) = options.case_insensitive {
                    return flag;
                }
                return options.platform_is_darwin || options.platform_is_win32;
            }
        }
    }
    if let Some(flag) = options.case_insensitive {
        return flag;
    }
    options.platform_is_darwin || options.platform_is_win32
}

/// True when `pattern` matches every possible string under [`wildcard_match`]:
/// one or more `*`, optionally followed by trailing ` *`.
pub fn is_universal_pattern(pattern: &str) -> bool {
    let base = pattern.strip_suffix(" *").unwrap_or(pattern);
    !base.is_empty() && base.bytes().all(|b| b == b'*')
}

fn matches_action(rule: &PermissionRule, action: &str, platform_is_win32: bool) -> bool {
    if rule.effect == PermissionEffect::Allow
        && rule.action != action
        && EXPLICIT_ACTIONS.contains(&action)
    {
        return false;
    }
    wildcard_match(action, &rule.action, platform_is_win32)
}

fn match_last<'a>(
    rules: &'a [PermissionRule],
    action: &str,
    resource: &str,
    options: &EvaluateOptions,
) -> Option<&'a PermissionRule> {
    let ignore_case = ignores_case(action, Some(resource), options);
    rules.iter().rev().find(|rule| {
        matches_action(rule, action, options.platform_is_win32)
            && wildcard_match(resource, &rule.resource, ignore_case)
    })
}

fn evaluate_rule<'a>(
    policy: &'a Policy,
    action: &str,
    resource: &str,
    options: &EvaluateOptions,
) -> Option<&'a PermissionRule> {
    match policy {
        Policy::Rules { rules } => match_last(rules, action, resource, options),
        Policy::Override { base, next } => match_last(next, action, resource, options)
            .or_else(|| evaluate_rule(base, action, resource, options)),
        Policy::Fallback { base, secondary } => {
            let primary = evaluate_rule(base, action, resource, options);
            if let Some(rule) = primary
                && rule.effect != PermissionEffect::Ask
            {
                return Some(rule);
            }
            evaluate_rule(secondary, action, resource, options).or(primary)
        }
    }
}

/// Evaluates `policy` for a single `(action, resource)` pair, defaulting to `ask`.
pub fn evaluate(
    policy: &Policy,
    action: &str,
    resource: &str,
    options: &EvaluateOptions,
) -> PermissionRule {
    evaluate_rule(policy, action, resource, options)
        .cloned()
        .unwrap_or_else(|| PermissionRule::new(action, "*", PermissionEffect::Ask))
}

/// Evaluates `policy` across multiple resources under the lattice `deny > ask > allow`.
pub fn evaluate_all(
    policy: &Policy,
    action: &str,
    resources: &[&str],
    options: &EvaluateOptions,
) -> PermissionEffect {
    let mut has_ask = false;
    for resource in resources {
        match evaluate(policy, action, resource, options).effect {
            PermissionEffect::Deny => return PermissionEffect::Deny,
            PermissionEffect::Ask => has_ask = true,
            PermissionEffect::Allow => {}
        }
    }
    if has_ask {
        PermissionEffect::Ask
    } else {
        PermissionEffect::Allow
    }
}

fn fold_reachable(
    mut reachable: BTreeSet<PermissionEffect>,
    rules: &[PermissionRule],
    action: &str,
    platform_is_win32: bool,
) -> BTreeSet<PermissionEffect> {
    for rule in rules {
        if !matches_action(rule, action, platform_is_win32) {
            continue;
        }
        if is_universal_pattern(&rule.resource) {
            reachable.clear();
            reachable.insert(rule.effect);
            continue;
        }
        reachable.insert(rule.effect);
    }
    reachable
}

/// Sound over-approximation of effects [`evaluate`] can return for any resource
/// of `action`.
pub fn reachable_effects(policy: &Policy, action: &str) -> BTreeSet<PermissionEffect> {
    reachable_effects_with_options(policy, action, &EvaluateOptions::posix())
}

/// Platform-aware variant of [`reachable_effects`].
pub fn reachable_effects_with_options(
    policy: &Policy,
    action: &str,
    options: &EvaluateOptions,
) -> BTreeSet<PermissionEffect> {
    match policy {
        Policy::Rules { rules } => {
            let mut init = BTreeSet::new();
            init.insert(PermissionEffect::Ask);
            fold_reachable(init, rules, action, options.platform_is_win32)
        }
        Policy::Override { base, next } => fold_reachable(
            reachable_effects_with_options(base, action, options),
            next,
            action,
            options.platform_is_win32,
        ),
        Policy::Fallback { base, secondary } => {
            let base_effects = reachable_effects_with_options(base, action, options);
            if !base_effects.contains(&PermissionEffect::Ask) {
                return base_effects;
            }
            let mut result = base_effects;
            result.remove(&PermissionEffect::Ask);
            for effect in reachable_effects_with_options(secondary, action, options) {
                result.insert(effect);
            }
            result
        }
    }
}

/// Sound whole-action denial check: true only when EVERY resource for `action`
/// is guaranteed `deny`.
pub fn is_action_denied(policy: &Policy, action: &str) -> bool {
    let effects = reachable_effects(policy, action);
    effects.len() == 1 && effects.contains(&PermissionEffect::Deny)
}

/// Sound check for whether any resource of `action` can evaluate to `deny`.
pub fn has_deny(policy: &Policy, action: &str) -> bool {
    reachable_effects(policy, action).contains(&PermissionEffect::Deny)
}

/// Diagnostic list of rules matching `action` for error reporting.
pub fn relevant(policy: &Policy, action: &str) -> Vec<PermissionRule> {
    relevant_with_options(policy, action, &EvaluateOptions::posix())
}

/// Platform-aware variant of [`relevant`].
pub fn relevant_with_options(
    policy: &Policy,
    action: &str,
    options: &EvaluateOptions,
) -> Vec<PermissionRule> {
    match policy {
        Policy::Rules { rules } => rules
            .iter()
            .filter(|r| matches_action(r, action, options.platform_is_win32))
            .cloned()
            .collect(),
        Policy::Override { base, next } => {
            let mut out = relevant_with_options(base, action, options);
            out.extend(
                next.iter()
                    .filter(|r| matches_action(r, action, options.platform_is_win32))
                    .cloned(),
            );
            out
        }
        Policy::Fallback { base, secondary } => {
            let base_rules = relevant_with_options(base, action, options);
            if !reachable_effects_with_options(base, action, options)
                .contains(&PermissionEffect::Ask)
            {
                return base_rules;
            }
            let mut out = relevant_with_options(secondary, action, options);
            out.extend(base_rules);
            out
        }
    }
}

fn live_scoped(
    mut acc: Vec<PermissionRule>,
    rules: &[PermissionRule],
    action: &str,
    platform_is_win32: bool,
) -> Vec<PermissionRule> {
    for rule in rules {
        if !matches_action(rule, action, platform_is_win32) {
            continue;
        }
        if is_universal_pattern(&rule.resource) {
            acc.clear();
            continue;
        }
        acc.push(rule.clone());
    }
    acc
}

/// Live non-universal rules matching `action` that have not been superseded by
/// a later universal rule.
pub fn scoped_rules(policy: &Policy, action: &str) -> Vec<PermissionRule> {
    scoped_rules_with_options(policy, action, &EvaluateOptions::posix())
}

/// Platform-aware variant of [`scoped_rules`].
pub fn scoped_rules_with_options(
    policy: &Policy,
    action: &str,
    options: &EvaluateOptions,
) -> Vec<PermissionRule> {
    match policy {
        Policy::Rules { rules } => {
            live_scoped(Vec::new(), rules, action, options.platform_is_win32)
        }
        Policy::Override { base, next } => live_scoped(
            scoped_rules_with_options(base, action, options),
            next,
            action,
            options.platform_is_win32,
        ),
        Policy::Fallback { base, secondary } => {
            let base_rules = scoped_rules_with_options(base, action, options);
            if !reachable_effects_with_options(base, action, options)
                .contains(&PermissionEffect::Ask)
            {
                return base_rules;
            }
            let mut out = scoped_rules_with_options(secondary, action, options);
            out.extend(base_rules);
            out
        }
    }
}

// ---------------------------------------------------------------------------
// Managed configuration policy (ported from OpenCode `managed-policy.ts`)
// ---------------------------------------------------------------------------

/// Effect of a managed configuration policy statement (`allow` or `deny`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ManagedEffect {
    Allow,
    Deny,
}

/// A managed configuration policy statement (e.g. `tool.use`, `mcp.use`, `skill.use`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedPolicyStatement {
    pub action: String,
    pub resource: String,
    pub effect: ManagedEffect,
    #[serde(default)]
    pub message: Option<String>,
}

/// Tool permission request evaluated against managed policies.
#[derive(Debug, Clone, Default)]
pub struct ManagedToolRequest {
    pub action: String,
    pub resources: Vec<String>,
    pub save: Vec<String>,
    pub metadata: Option<Value>,
}

/// Result of [`managed_tool_policy`]: either a hard deny (with message) or a
/// forced interactive `ask`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagedToolDecision {
    Deny { message: Option<String> },
    Ask,
}

/// Returns the last matching managed policy statement for `(action, resource)`.
pub fn managed_match<'a>(
    policies: &'a [ManagedPolicyStatement],
    action: &str,
    resource: &str,
    ignore_case: bool,
) -> Option<&'a ManagedPolicyStatement> {
    policies
        .iter()
        .rev()
        .find(|p| p.action == action && wildcard_match(resource, &p.resource, ignore_case))
}

/// Evaluates a managed policy list for `(action, resource)`, defaulting to `allow`.
pub fn managed_decision(
    policies: &[ManagedPolicyStatement],
    action: &str,
    resource: &str,
    ignore_case: bool,
) -> ManagedEffect {
    managed_match(policies, action, resource, ignore_case)
        .map(|p| p.effect)
        .unwrap_or(ManagedEffect::Allow)
}

fn opaque_shell_denied(policies: &[ManagedPolicyStatement], action: &str) -> bool {
    policies
        .iter()
        .rev()
        .find(|p| {
            p.action == action
                && match p.effect {
                    ManagedEffect::Allow => p.resource == "*" || p.resource == "shell:*",
                    ManagedEffect::Deny => p.resource == "*" || p.resource.starts_with("shell:"),
                }
        })
        .is_some_and(|p| p.effect == ManagedEffect::Deny)
}

/// Deciding managed tool policy for a permission request (`tool.use` deny
/// outranks `experimental.tool.auto` deny; opaque shell commands degrade to `ask`).
pub fn managed_tool_policy(
    policies: &[ManagedPolicyStatement],
    request: &ManagedToolRequest,
    options: &EvaluateOptions,
) -> Option<ManagedToolDecision> {
    for resource in &request.resources {
        let key = format!("{}:{resource}", request.action);
        let ic = ignores_case(&request.action, Some(resource), options);
        if let Some(stmt) = managed_match(policies, "tool.use", &key, ic)
            && stmt.effect == ManagedEffect::Deny
        {
            return Some(ManagedToolDecision::Deny {
                message: stmt.message.clone(),
            });
        }
    }

    let auto_denied = request.resources.iter().any(|resource| {
        let key = format!("{}:{resource}", request.action);
        let ic = ignores_case(&request.action, Some(resource), options);
        managed_match(policies, "experimental.tool.auto", &key, ic)
            .is_some_and(|stmt| stmt.effect == ManagedEffect::Deny)
    });
    if auto_denied {
        return Some(ManagedToolDecision::Ask);
    }

    let has_opaque_reason = request
        .metadata
        .as_ref()
        .and_then(|m| m.get("reason"))
        .and_then(Value::as_str)
        .is_some();
    if request.action == "shell"
        && has_opaque_reason
        && (opaque_shell_denied(policies, "tool.use")
            || opaque_shell_denied(policies, "experimental.tool.auto"))
    {
        return Some(ManagedToolDecision::Ask);
    }

    None
}

/// True when `experimental.permission.save` denies saving or replaying
/// approvals for any resource or save pattern in `request`.
pub fn managed_save_denied(
    policies: &[ManagedPolicyStatement],
    request: &ManagedToolRequest,
    options: &EvaluateOptions,
) -> bool {
    request
        .resources
        .iter()
        .chain(request.save.iter())
        .any(|resource| {
            let key = format!("{}:{resource}", request.action);
            let ic = ignores_case(&request.action, Some(resource), options);
            managed_match(policies, "experimental.permission.save", &key, ic)
                .is_some_and(|stmt| stmt.effect == ManagedEffect::Deny)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wildcard_matches_globs_trailing_args_and_paths() {
        assert!(wildcard_match("git status", "git status *", false));
        assert!(wildcard_match("git status --short", "git status *", false));
        assert!(!wildcard_match("git statusx", "git status *", false));

        assert!(wildcard_match("src\\app\\main.rs", "src/app/*.rs", false));
        assert!(wildcard_match("line1\nline2", "line1*line2", false));
        assert!(wildcard_match("a", "?", false));
        assert!(!wildcard_match("ab", "?", false));

        assert!(wildcard_match(".OPENCODE/config.json", ".opencode/*", true));
        assert!(!wildcard_match(".OPENCODE/config.json", ".opencode/*", false));

        // Optional trailing " *" on pattern `" *"` matches empty, space, and space+args
        assert!(wildcard_match("", " *", false));
        assert!(wildcard_match(" foo", " *", false));
        assert!(!wildcard_match("foo", " *", false));
    }

    #[test]
    fn universal_pattern_and_ignores_case_match_opencode() {
        assert!(is_universal_pattern("*"));
        assert!(is_universal_pattern("***"));
        assert!(is_universal_pattern("* *"));
        assert!(!is_universal_pattern(""));
        assert!(!is_universal_pattern(" *"));
        assert!(!is_universal_pattern("*.rs"));

        let posix = EvaluateOptions::posix();
        assert!(!ignores_case("read", Some("/etc/hosts"), &posix));
        assert!(ignores_case("read", Some("C:\\Users\\a.txt"), &posix));
        assert!(ignores_case("read", Some("local:C:/a.txt"), &posix));
        assert!(!ignores_case("read", Some("wrk_abc123:/src/a.rs"), &posix));
        assert!(ignores_case("read", Some("wrk_abc123:C:/src/a.rs"), &posix));
        assert!(!ignores_case("shell", Some("C:/Windows"), &posix));

        let darwin = EvaluateOptions::darwin();
        assert!(ignores_case("edit", Some("/Users/dev/App.kt"), &darwin));
        assert!(!ignores_case("shell", Some("ls"), &darwin));

        let mut machine_opts = EvaluateOptions::posix();
        machine_opts
            .machine_case_insensitive
            .insert("gpu-box".into(), true);
        assert!(ignores_case("read", Some("gpu-box:/work/a.rs"), &machine_opts));
    }

    #[test]
    fn policy_override_fallback_and_explicit_actions() {
        let defaults = Policy::from_rules(vec![
            PermissionRule::new("*", "*", PermissionEffect::Allow),
            PermissionRule::new("edit", "*.env", PermissionEffect::Deny),
            PermissionRule::new("shell", "git push *", PermissionEffect::Ask),
        ]);
        let saved = Policy::from_rules(vec![
            PermissionRule::new("shell", "git push *", PermissionEffect::Allow),
            PermissionRule::new("edit", "*.env", PermissionEffect::Allow),
        ]);
        let combined = defaults.fallback(saved);
        let opts = EvaluateOptions::posix();

        // Fallback settles `ask` -> `allow`
        assert_eq!(
            evaluate(&combined, "shell", "git push origin main", &opts).effect,
            PermissionEffect::Allow
        );
        // Fallback NEVER overrides `deny`
        assert_eq!(
            evaluate(&combined, "edit", "prod.env", &opts).effect,
            PermissionEffect::Deny
        );
        // Explicit action `artifact_publish` ignores blanket `*` allow and asks instead
        assert_eq!(
            evaluate(&combined, "artifact_publish", "report.pdf", &opts).effect,
            PermissionEffect::Ask
        );
        // Named allow DOES grant `artifact_publish`
        let granted = combined.clone().override_with(vec![PermissionRule::new(
            "artifact_publish",
            "*",
            PermissionEffect::Allow,
        )]);
        assert_eq!(
            evaluate(&granted, "artifact_publish", "report.pdf", &opts).effect,
            PermissionEffect::Allow
        );

        // Lattice: deny > ask > allow
        assert_eq!(
            evaluate_all(&combined, "edit", &["src/lib.rs", "prod.env"], &opts),
            PermissionEffect::Deny
        );
    }

    #[test]
    fn reachable_effects_is_action_denied_and_scoped_rules() {
        let p = Policy::from_rules(vec![
            PermissionRule::new("shell", "rm *", PermissionEffect::Deny),
            PermissionRule::new("shell", "*", PermissionEffect::Deny),
        ]);
        assert!(is_action_denied(&p, "shell"));
        assert!(has_deny(&p, "shell"));
        assert!(scoped_rules(&p, "shell").is_empty());

        let with_narrow_allow = p.override_with(vec![PermissionRule::new(
            "shell",
            "git status *",
            PermissionEffect::Allow,
        )]);
        assert!(!is_action_denied(&with_narrow_allow, "shell"));
        assert!(has_deny(&with_narrow_allow, "shell"));
        assert_eq!(scoped_rules(&with_narrow_allow, "shell").len(), 1);
        assert_eq!(relevant(&with_narrow_allow, "shell").len(), 3);
    }

    #[test]
    fn managed_policy_tool_and_save_rules() {
        let stmts = vec![
            ManagedPolicyStatement {
                action: "mcp.use".into(),
                resource: "untrusted-*".into(),
                effect: ManagedEffect::Deny,
                message: Some("Blocked by policy".into()),
            },
            ManagedPolicyStatement {
                action: "tool.use".into(),
                resource: "shell:rm *".into(),
                effect: ManagedEffect::Deny,
                message: Some("Destructive shell blocked".into()),
            },
            ManagedPolicyStatement {
                action: "experimental.tool.auto".into(),
                resource: "shell:git push *".into(),
                effect: ManagedEffect::Deny,
                message: None,
            },
            ManagedPolicyStatement {
                action: "experimental.permission.save".into(),
                resource: "shell:sudo *".into(),
                effect: ManagedEffect::Deny,
                message: None,
            },
        ];

        let opts = EvaluateOptions::posix();
        assert_eq!(
            managed_decision(&stmts, "mcp.use", "untrusted-db", false),
            ManagedEffect::Deny
        );
        assert_eq!(
            managed_decision(&stmts, "mcp.use", "github", false),
            ManagedEffect::Allow
        );

        let rm_req = ManagedToolRequest {
            action: "shell".into(),
            resources: vec!["rm -rf /tmp/x".into()],
            ..Default::default()
        };
        assert_eq!(
            managed_tool_policy(&stmts, &rm_req, &opts),
            Some(ManagedToolDecision::Deny {
                message: Some("Destructive shell blocked".into())
            })
        );

        let push_req = ManagedToolRequest {
            action: "shell".into(),
            resources: vec!["git push origin main".into()],
            ..Default::default()
        };
        assert_eq!(
            managed_tool_policy(&stmts, &push_req, &opts),
            Some(ManagedToolDecision::Ask)
        );

        let opaque_req = ManagedToolRequest {
            action: "shell".into(),
            resources: vec!["eval $CMD".into()],
            metadata: Some(json!({ "reason": "dynamic expansion" })),
            ..Default::default()
        };
        assert_eq!(
            managed_tool_policy(&stmts, &opaque_req, &opts),
            Some(ManagedToolDecision::Ask)
        );

        let sudo_req = ManagedToolRequest {
            action: "shell".into(),
            resources: vec!["echo ok".into()],
            save: vec!["sudo apt update".into()],
            ..Default::default()
        };
        assert!(managed_save_denied(&stmts, &sudo_req, &opts));
    }
}
