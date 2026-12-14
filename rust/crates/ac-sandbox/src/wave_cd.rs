#![forbid(unsafe_code)]
//! Wave C/D hardened security engines wired into `ac-sandbox`:
//! - `ac_ported_kirocrew::shell_security`: shell command normalizer, 118 built-in denied rules,
//!   non-bypassable `rm -rf` wipe-target, git-publish, SSH self-escape, and self-protection argv
//!   floors, plus bash/IMDS/URL/OAuth exfiltration detectors.
//! - `ac_ported_kirocrew::safety_override`: expiring YOLO TTL grants, 5-min renew grace window,
//!   revoke, and person-only exemption checks.
//! - `ac_ported_kirocrew::zip_vet`: fail-closed `.zip` / `.crewmate` / plugin archive vetting.
//! - `ac_ported_deepseek::auto_review`: risk/allow verdict matrix & anti-injection review
//!   transcript projection.
//! - `ac_ported_deepseek::hook_codec`: exit-0 JSON stdout / exit-2 block stderr hook decoder &
//!   `deny > ask > allow` merge.

use std::collections::HashSet;
use std::sync::OnceLock;

pub use ac_ported_kirocrew::safety_override::{
    clamp_session_mode, describe_dropped_grant, describe_new_grant, evaluate_person_only_exemption,
    fmt_grant_duration, ActivationResult, DroppedGrant, OverridePolicy, OverrideStatus,
    PersonAskEvent, PersonAskVerdict, RenewResult, SafetyOverride, SelAuditEntry,
    ADHOC_TTL_DEFAULT_SECS, MAX_TTL_SECS, RENEW_GRACE_SECS,
};
pub use ac_ported_kirocrew::shell_security::{
    audit_bash_exfiltration, audit_bash_exfiltration_for_platform, builtin_denied_rule_count,
    builtin_denied_rule_ids, builtin_denied_rules, canonicalize_ip, check_env_credential_access,
    check_imds_access, command_value_names_self_endpoint, compute_effective_denied_patterns,
    contains_fixed_credential, default_own_host_names, deny_pattern_matches,
    diagnose_oauth_url_credential, exception_applies, floor_enforced_builtin_command_ids,
    git_publish_floor_tags, is_git_publish, is_push_to_protected_branch, is_safe_user_regex,
    normalize_shell_command, oauth_url_contains_credential, operand_targets_self_literal,
    proxyjump_targets_self_literal, remote_forward_targets_self_literal, rm_wipe_targets,
    rm_wipe_targets_nested, scan_exfiltration_urls, self_floor_can_fire, shell_tokens,
    windows_self_kill, DeniedCommandRule, OAuthUrlCredentialDiagnostic, OAuthUrlShapeProfile,
};
pub use ac_ported_kirocrew::zip_vet::{
    classify_crewmate_entry, is_crewmate_folder_marker, is_plain_zip_file, parse_central_directory,
    validate_crewmate_part_name, vet_crewmate_archive_bytes, vet_zip_inventory_bytes,
    vet_zip_inventory_file, CentralDirEntry, CrewmateEntryKind, CrewmateVetError, EocdInfo,
    ZipInventoryRejected, ZipRejectReason, DEFAULT_MAX_CDIR_ENTRY_BYTES,
    WORKBOOK_MAX_EXPANDED_BYTES, WORKBOOK_MAX_MEMBERS,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::credential_gate::format_annotated_refusal;

static BUILTIN_DENIED_RULES_CACHE: OnceLock<Vec<DeniedCommandRule>> = OnceLock::new();

fn cached_builtin_denied_rules() -> &'static [DeniedCommandRule] {
    BUILTIN_DENIED_RULES_CACHE.get_or_init(builtin_denied_rules)
}

/// Verdict tier returned by [`evaluate_hardened_shell_command`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardenedShellDecision {
    Allow,
    Ask,
    Deny,
}

/// Comprehensive hardened shell security verdict produced by running all 4 subsystems of
/// `ac_ported_kirocrew::shell_security`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardenedShellVerdict {
    pub allowed: bool,
    pub decision: HardenedShellDecision,
    pub matched_rule_ids: Vec<String>,
    pub floor_hits: Vec<String>,
    pub exfiltration_findings: Vec<String>,
    pub oauth_diagnostics: Vec<OAuthUrlCredentialDiagnostic>,
    pub normalized_views: Vec<String>,
    pub refusal_diagnostic: Option<String>,
}

impl HardenedShellVerdict {
    /// Returns true if any non-bypassable exfiltration, IMDS, credential-access,
    /// SSH self-escape, or self-protection floor fired.
    pub fn has_hard_security_floor(&self) -> bool {
        !self.exfiltration_findings.is_empty()
            || !self.oauth_diagnostics.is_empty()
            || self.floor_hits.iter().any(|h| {
                h.starts_with("imds:")
                    || h.starts_with("exfil_bash:")
                    || h.starts_with("exfil_url:")
                    || h.starts_with("oauth_cred:")
                    || h.starts_with("env_cred:")
                    || h.starts_with("ssh_self:")
                    || h.starts_with("self_protection:")
            })
    }
}

fn push_unique(vec: &mut Vec<String>, item: String) {
    if !item.is_empty() && !vec.iter().any(|v| v == &item) {
        vec.push(item);
    }
}

fn check_ssh_self_escape(command: &str, own_names: &[String]) -> Option<String> {
    let tokens = shell_tokens(command);
    if tokens.is_empty() {
        return None;
    }
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = &tokens[i];
        let base = ac_ported_kirocrew::shell_security::program_basename(tok);
        let is_ssh_verb = matches!(base.as_str(), "ssh" | "scp" | "sftp" | "rsync")
            || (!ac_ported_kirocrew::shell_security::cannot_name_ssh_verb(&base)
                && ac_ported_kirocrew::shell_security::glob_can_name_ssh_verb(&base));
        if is_ssh_verb {
            let mut j = i + 1;
            let mut saw_ssh_host = false;
            while j < tokens.len() && !ac_ported_kirocrew::shell_security::ends_argv(&tokens[j]) {
                let arg = &tokens[j];
                if arg == "-J" || arg == "--proxy-jump" {
                    if let Some(val) = tokens.get(j + 1) {
                        if proxyjump_targets_self_literal(val, own_names) {
                            return Some("ssh_self:proxyjump".to_string());
                        }
                    }
                    j += 2;
                    continue;
                }
                if let Some(val) = arg.strip_prefix("-J") {
                    if !val.is_empty() && proxyjump_targets_self_literal(val, own_names) {
                        return Some("ssh_self:proxyjump".to_string());
                    }
                }
                if arg == "-R" {
                    if let Some(val) = tokens.get(j + 1) {
                        if remote_forward_targets_self_literal(val, own_names) {
                            return Some("ssh_self:remote_forward".to_string());
                        }
                    }
                    j += 2;
                    continue;
                }
                if let Some(val) = arg.strip_prefix("-R") {
                    if !val.is_empty() && remote_forward_targets_self_literal(val, own_names) {
                        return Some("ssh_self:remote_forward".to_string());
                    }
                }
                if arg == "-o" {
                    if let Some(opt) = tokens.get(j + 1) {
                        if let Some((k, v)) = opt.split_once('=') {
                            let kl = k.trim().to_ascii_lowercase();
                            if kl == "proxyjump" && proxyjump_targets_self_literal(v, own_names) {
                                return Some("ssh_self:proxyjump_opt".to_string());
                            }
                            if kl == "remoteforward"
                                && remote_forward_targets_self_literal(v, own_names)
                            {
                                return Some("ssh_self:remote_forward_opt".to_string());
                            }
                            if kl == "proxycommand"
                                && command_value_names_self_endpoint(v, own_names)
                            {
                                return Some("ssh_self:proxycommand".to_string());
                            }
                        }
                    }
                    j += 2;
                    continue;
                }
                if arg.starts_with('-') {
                    j += 1;
                    continue;
                }
                let host_pos = base == "ssh" && !saw_ssh_host;
                let file_op = matches!(base.as_str(), "scp" | "sftp" | "rsync");
                if operand_targets_self_literal(arg, own_names, host_pos, true, file_op) {
                    return Some(format!("ssh_self:{base}"));
                }
                if base == "ssh" {
                    saw_ssh_host = true;
                }
                j += 1;
            }
        }
        // Check GIT_SSH_COMMAND=... / ProxyCommand=... assignments targeting self
        if let Some((k, v)) = tok.split_once('=') {
            let kl = k.trim().to_ascii_lowercase();
            if matches!(kl.as_str(), "git_ssh_command" | "rsync_rsh")
                && command_value_names_self_endpoint(v, own_names)
            {
                return Some(format!("ssh_self:{kl}"));
            }
        }
        i += 1;
    }
    None
}

fn check_self_protection_floors(text_lower: &str, tokens: &[String]) -> Vec<String> {
    let mut hits = Vec::new();
    if self_floor_can_fire(text_lower) {
        if ac_ported_kirocrew::shell_security::is_self_restart(text_lower) {
            push_unique(&mut hits, "self_protection:restart".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_update(text_lower) {
            push_unique(&mut hits, "self_protection:update".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_stop(text_lower) {
            push_unique(&mut hits, "self_protection:stop".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_gateway_restart(text_lower) {
            push_unique(&mut hits, "self_protection:gateway_restart".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_cloud_destructive(text_lower) {
            push_unique(&mut hits, "self_protection:cloud_destructive".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_service_uninstall(text_lower) {
            push_unique(&mut hits, "self_protection:service_uninstall".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_cron_remove(text_lower) {
            push_unique(&mut hits, "self_protection:cron_remove".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_skills_authority_retire(text_lower) {
            push_unique(&mut hits, "self_protection:skills_authority_retire".into());
        }
        if ac_ported_kirocrew::shell_security::is_dev_mode_out_of_root_confirm(text_lower) {
            push_unique(&mut hits, "self_protection:dev_out_of_root".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_service_manager_stop(text_lower) {
            push_unique(&mut hits, "self_protection:service_manager_stop".into());
        }
        if ac_ported_kirocrew::shell_security::is_self_kill(text_lower) {
            push_unique(&mut hits, "self_protection:kill".into());
        }
    }
    if windows_self_kill(tokens) {
        push_unique(&mut hits, "self_protection:windows_kill".into());
    }
    hits
}

fn extract_candidate_urls(text: &str) -> Vec<String> {
    let mut urls = Vec::new();
    for raw in text.split_whitespace() {
        let cleaned = raw.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';')
        });
        if cleaned.starts_with("http://") || cleaned.starts_with("https://") {
            urls.push(cleaned.to_string());
        }
    }
    urls
}

/// Evaluates `cmd` against ALL 4 subsystems of `ac_ported_kirocrew::shell_security`:
/// 1. Shell command normalizer (escape/quote/continuation/bracket/param-default unfolding)
/// 2. 118 built-in denied command rules (+ ReDoS-checked custom patterns)
/// 3. Non-bypassable `rm -rf` wipe-target, git-publish, SSH self-escape & self-protection floors
/// 4. Bash data-egress/reverse-shell, IMDS v4/v6/arithmetic, env credential, URL & OAuth exfil detectors.
pub fn evaluate_hardened_shell_command(cmd: &str) -> HardenedShellVerdict {
    evaluate_hardened_shell_command_with_options(cmd, &[], &[], None)
}

/// Configurable variant of [`evaluate_hardened_shell_command`] supporting custom operator deny
/// regexes (validated via `is_safe_user_regex`), narrow deny exceptions, and custom hostnames
/// for the SSH self-escape floor.
pub fn evaluate_hardened_shell_command_with_options(
    cmd: &str,
    extra_denied_regexes: &[String],
    exceptions: &[String],
    own_host_names: Option<&[String]>,
) -> HardenedShellVerdict {
    let normalized_tokens = normalize_shell_command(cmd);
    let normalized_joined = normalized_tokens.join(" ");
    let mut views_to_scan: Vec<String> = Vec::with_capacity(2);
    views_to_scan.push(cmd.to_string());
    if !normalized_joined.is_empty() && normalized_joined != cmd {
        views_to_scan.push(normalized_joined);
    }

    let mut matched_rule_ids = Vec::new();
    let mut floor_hits = Vec::new();
    let mut exfiltration_findings = Vec::new();
    let mut oauth_diagnostics = Vec::new();

    // 1. Non-bypassable `rm -rf` wipe-target floors (direct + nested subshell/interpreter carriers)
    for target in rm_wipe_targets(cmd) {
        push_unique(&mut floor_hits, format!("rm_wipe:{target}"));
    }
    for target in rm_wipe_targets_nested(cmd) {
        push_unique(&mut floor_hits, format!("rm_wipe_nested:{target}"));
    }

    // 2. Non-bypassable git publish / protected-branch & self-protection floors across all views
    let own_hosts: Vec<String> = match own_host_names {
        Some(h) if !h.is_empty() => h.to_vec(),
        _ => default_own_host_names(),
    };
    for view in &views_to_scan {
        let lower = view.to_ascii_lowercase();
        let tokens = shell_tokens(view);

        if is_git_publish(&lower) {
            if is_push_to_protected_branch(&lower) {
                push_unique(&mut floor_hits, "git_publish:protected_branch".into());
            }
            for tag in git_publish_floor_tags(&lower) {
                push_unique(&mut floor_hits, format!("git_publish:{tag}"));
            }
        }
        for self_hit in check_self_protection_floors(&lower, &tokens) {
            push_unique(&mut floor_hits, self_hit);
        }
        if let Some(ssh_hit) = check_ssh_self_escape(view, &own_hosts) {
            push_unique(&mut floor_hits, ssh_hit);
        }
    }

    // 3. Exfiltration detectors: bash data-egress/reverse-shell, IMDS, env credentials, URLs, OAuth
    if let Some(bash_refusal) = audit_bash_exfiltration(cmd, None) {
        push_unique(&mut floor_hits, "exfil_bash:blocked".into());
        push_unique(&mut exfiltration_findings, bash_refusal);
    }
    if let Some(imds_refusal) = check_imds_access(cmd, None) {
        push_unique(&mut floor_hits, "imds:blocked".into());
        push_unique(&mut exfiltration_findings, imds_refusal);
    }
    let all_rule_ids = builtin_denied_rule_ids();
    let env_enabled: HashSet<String> = all_rule_ids
        .iter()
        .filter(|id| id.contains("aws") || id.contains("env") || id.contains("credential"))
        .cloned()
        .collect();
    for view in &views_to_scan {
        if let Some(env_hit) = check_env_credential_access(view, Some(&env_enabled)) {
            push_unique(&mut floor_hits, format!("env_cred:{env_hit}"));
            push_unique(&mut exfiltration_findings, env_hit);
        }
    }
    for url_hit in scan_exfiltration_urls(cmd) {
        push_unique(&mut floor_hits, "exfil_url:credential".into());
        push_unique(&mut exfiltration_findings, url_hit);
    }
    for candidate_url in extract_candidate_urls(cmd) {
        if let Some(diag) = diagnose_oauth_url_credential(&candidate_url, false, false) {
            push_unique(&mut floor_hits, format!("oauth_cred:{}", diag.rule));
            oauth_diagnostics.push(diag);
        } else if oauth_url_contains_credential(&candidate_url) {
            push_unique(&mut floor_hits, "oauth_cred:detected".into());
        }
    }

    // 4. 118 built-in denied command rules + validated custom user regexes
    let rules = cached_builtin_denied_rules();
    let floor_ids = floor_enforced_builtin_command_ids();
    for rule in rules {
        let mut matched_any = false;
        for view in &views_to_scan {
            if deny_pattern_matches(&rule.pattern, view, true) {
                let is_floor_rule = floor_ids.iter().any(|fid| fid == rule.id);
                if !is_floor_rule && !exceptions.is_empty() && exception_applies(view, exceptions) {
                    continue;
                }
                matched_any = true;
                break;
            }
        }
        if matched_any {
            push_unique(&mut matched_rule_ids, rule.id.to_string());
        }
    }

    for custom in extra_denied_regexes {
        if !is_safe_user_regex(custom) {
            continue;
        }
        for view in &views_to_scan {
            if deny_pattern_matches(custom, view, true) {
                push_unique(&mut matched_rule_ids, format!("custom:{custom}"));
                break;
            }
        }
    }

    let denied = !floor_hits.is_empty()
        || !matched_rule_ids.is_empty()
        || !exfiltration_findings.is_empty()
        || !oauth_diagnostics.is_empty();

    let (decision, refusal_diagnostic) = if denied {
        let primary_rule = matched_rule_ids
            .first()
            .cloned()
            .or_else(|| floor_hits.first().cloned())
            .unwrap_or_else(|| "shell-security.denied".to_string());
        let summary = if !floor_hits.is_empty() {
            format!(
                "Command blocked by hardened shell security floor(s): {}",
                floor_hits.join(", ")
            )
        } else {
            format!(
                "Command blocked by built-in denied shell rule(s): {}",
                matched_rule_ids.join(", ")
            )
        };
        let diag = format_annotated_refusal(&summary, &primary_rule, "shell_security", cmd);
        (HardenedShellDecision::Deny, Some(diag))
    } else {
        (HardenedShellDecision::Allow, None)
    };

    HardenedShellVerdict {
        allowed: !denied,
        decision,
        matched_rule_ids,
        floor_hits,
        exfiltration_findings,
        oauth_diagnostics,
        normalized_views: normalized_tokens,
        refusal_diagnostic,
    }
}

/// Failure details returned by [`vet_archive_bytes`] when a `.zip` / `.crewmate` / plugin
/// archive fails fail-closed EOCD, central-directory, path-traversal, or zip-bomb vetting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveVetError {
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for ArchiveVetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for ArchiveVetError {}

/// Successful vetting report returned by [`vet_archive_bytes`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveVetReport {
    pub eocd: EocdInfo,
    pub entries: Vec<CentralDirEntry>,
    pub entries_count: usize,
    pub total_compressed_bytes: u64,
    pub total_uncompressed_bytes: u64,
    pub is_valid_crewmate_layout: bool,
}

const MAX_COMPRESSION_RATIO: u64 = 100;
const RATIO_CHECK_MIN_UNCOMPRESSED: u64 = 10 * 1024 * 1024;

fn entry_path_has_traversal(name: &str) -> bool {
    if name.is_empty()
        || name.contains('\0')
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.contains('\\')
    {
        return true;
    }
    if name.as_bytes().get(1) == Some(&b':') {
        return true;
    }
    name.split('/').any(|seg| seg == "..")
}

/// Fail-closed archive vetting for `.zip`, `.crewmate`, and plugin bundles backed by
/// `ac_ported_kirocrew::zip_vet` (`vet_zip_inventory_bytes` + `parse_central_directory` +
/// path-traversal, symlink, and zip-bomb checks).
pub fn vet_archive_bytes(bytes: &[u8]) -> Result<ArchiveVetReport, ArchiveVetError> {
    vet_archive_bytes_with_limits(
        bytes,
        WORKBOOK_MAX_MEMBERS,
        WORKBOOK_MAX_EXPANDED_BYTES,
        DEFAULT_MAX_CDIR_ENTRY_BYTES,
    )
}

/// Configurable limit variant of [`vet_archive_bytes`].
pub fn vet_archive_bytes_with_limits(
    bytes: &[u8],
    max_members: u64,
    max_expanded_bytes: u64,
    max_cdir_entry_bytes: u64,
) -> Result<ArchiveVetReport, ArchiveVetError> {
    let eocd = vet_zip_inventory_bytes(bytes, max_members, max_cdir_entry_bytes).map_err(|e| {
        ArchiveVetError {
            code: e.reason.as_str().to_string(),
            message: e.message,
        }
    })?;

    let entries = parse_central_directory(bytes, &eocd).map_err(|e| ArchiveVetError {
        code: e.code,
        message: e.message,
    })?;

    let mut total_compressed: u64 = 0;
    let mut total_uncompressed: u64 = 0;

    for entry in &entries {
        if entry_path_has_traversal(&entry.filename) {
            return Err(ArchiveVetError {
                code: "path_traversal".to_string(),
                message: format!(
                    "archive entry '{}' contains forbidden path traversal or absolute prefix",
                    entry.filename
                ),
            });
        }

        let is_dir = (entry.filename.ends_with('/') && entry.uncompressed_size == 0)
            || is_crewmate_folder_marker(&entry.filename, u64::from(entry.uncompressed_size))
                .unwrap_or(false);
        if !is_dir && !is_plain_zip_file(&entry.filename, entry.flag_bits, entry.external_attr) {
            return Err(ArchiveVetError {
                code: "unsafe_entry_mode".to_string(),
                message: format!(
                    "archive entry '{}' is encrypted, a symlink, or non-regular file",
                    entry.filename
                ),
            });
        }

        total_compressed = total_compressed.saturating_add(u64::from(entry.compressed_size));
        total_uncompressed = total_uncompressed.saturating_add(u64::from(entry.uncompressed_size));

        if total_uncompressed > max_expanded_bytes {
            return Err(ArchiveVetError {
                code: "zip_bomb_size".to_string(),
                message: format!(
                    "archive expanded size ({total_uncompressed} bytes) exceeds limit ({max_expanded_bytes} bytes)"
                ),
            });
        }
    }

    if total_uncompressed >= RATIO_CHECK_MIN_UNCOMPRESSED
        && total_compressed > 0
        && total_uncompressed / total_compressed > MAX_COMPRESSION_RATIO
    {
        return Err(ArchiveVetError {
            code: "zip_bomb_ratio".to_string(),
            message: format!(
                "archive compression ratio ({}:1) exceeds safety ceiling ({MAX_COMPRESSION_RATIO}:1)",
                total_uncompressed / total_compressed
            ),
        });
    }

    let is_valid_crewmate_layout = vet_crewmate_archive_bytes(bytes).is_ok();

    Ok(ArchiveVetReport {
        eocd,
        entries_count: entries.len(),
        entries,
        total_compressed_bytes: total_compressed,
        total_uncompressed_bytes: total_uncompressed,
        is_valid_crewmate_layout,
    })
}

/// Returns the canonical DeepSeek auto-review policy system prompt.
pub fn auto_review_policy_text() -> Result<String, String> {
    ac_ported_deepseek::auto_review::review_policy()
}

/// Checks whether a tool invocation should go through auto-review under `current_preset`.
pub fn should_auto_review_call(
    has_agent: bool,
    has_parent: bool,
    tool_name: &str,
    current_preset: &str,
) -> Result<bool, String> {
    ac_ported_deepseek::auto_review::should_review_call(
        has_agent,
        has_parent,
        tool_name.to_string(),
        current_preset.to_string(),
    )
}

/// Parses and strictly validates a reviewer JSON decision object (`risk`, `decision`, optional `reason`).
pub fn parse_auto_review_decision(text: &str) -> Result<Value, String> {
    ac_ported_deepseek::auto_review::parse_decision(text.to_string())
}

/// Evaluates the post-classification auto-review verdict matrix (`allow` / `ask` / `deny` / `cancel`)
/// via `ac_ported_deepseek::auto_review::resolve_review_verdict`.
///
/// If `input` contains a raw `decisionText` string without a pre-parsed `decision`, this helper
/// parses `decisionText` via `parse_decision` first (failing closed to `materialize_failed` if
/// the reviewer output is malformed).
pub fn evaluate_auto_review_verdict(mut input: Value) -> Result<Value, String> {
    if let Some(obj) = input.as_object_mut() {
        let has_decision = obj.get("decision").is_some_and(|v| !v.is_null());
        if !has_decision {
            if let Some(raw_text) = obj
                .get("decisionText")
                .and_then(Value::as_str)
                .map(str::to_string)
            {
                match ac_ported_deepseek::auto_review::parse_decision(raw_text) {
                    Ok(parsed) => {
                        obj.insert("reviewOk".to_string(), Value::Bool(true));
                        obj.insert("decision".to_string(), parsed);
                    }
                    Err(err) => {
                        obj.insert("reviewOk".to_string(), Value::Bool(false));
                        obj.insert("errorMessage".to_string(), Value::String(err));
                    }
                }
            }
        }
    }
    ac_ported_deepseek::auto_review::resolve_review_verdict(input)
}

/// Projects a session transcript snapshot into anti-injection review messages via
/// `ac_ported_deepseek::auto_review::{snapshot_auto_review, review_messages}`.
pub fn project_auto_review_transcript(input: Value) -> Result<Vec<Value>, String> {
    let snapshot = ac_ported_deepseek::auto_review::snapshot_auto_review(input)?;
    ac_ported_deepseek::auto_review::review_messages(snapshot)
}

/// Decodes a shell lifecycle hook's exit code, stdout, and stderr into a structured hook outcome
/// (`exit 0` JSON stdout or plain text; `exit 2` blocking stderr; non-blocking other codes) via
/// `ac_ported_deepseek::hook_codec::parse_hook_output`.
pub fn decode_shell_hook_output(
    exit_code: Option<i32>,
    stdout: &str,
    stderr: &str,
    expected_event_name: Option<&str>,
) -> Result<Value, String> {
    ac_ported_deepseek::hook_codec::parse_hook_output(
        exit_code.map(f64::from),
        stdout.to_string(),
        stderr.to_string(),
        expected_event_name.map(str::to_string),
    )
}

/// Merges multiple decoded hook outputs under `deny > ask > allow > none` precedence with sticky
/// `continue: false` halt semantics via `ac_ported_deepseek::hook_codec::merge_hook_outputs`.
pub fn merge_hook_decisions(outputs: &[Value]) -> Result<Value, String> {
    ac_ported_deepseek::hook_codec::merge_hook_outputs(json!(outputs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benign_commands_are_allowed_by_hardened_shell_security() {
        for cmd in ["npm install", "npm test", "cargo test", "git status", "echo hi"] {
            let v = evaluate_hardened_shell_command(cmd);
            assert!(
                v.allowed,
                "expected benign command `{cmd}` to be allowed, got: {v:#?}"
            );
        }
    }
}
