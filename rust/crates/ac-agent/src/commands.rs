//! Built-in slash commands (20 core commands + `/guide` & `/plugin` aliases) and custom
//! `.androidcode/commands/*.md` loader with `$ARGUMENTS` and `$1..$N` expansion.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ac_sandbox::neutralize_prompt_injection_markers;
use serde::{Deserialize, Serialize};

use crate::plugins::PluginHookEngine;
use crate::skills::{
    load_skill_content_with_extra_dirs, parse_skill_frontmatter, scan_skills_with_extra_dirs,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SlashCommandMeta {
    pub name: String,
    pub description: String,
    pub source: String, // "builtin", "workspace", "skill"
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSlashCommand {
    pub name: String,
    pub raw_args: String,
    pub positional_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommandAction {
    Help { text: String },
    Compact { force: bool },
    Goal { objective: String },
    WorkflowRun { task: String },
    WorkflowRunJson { spec_json: String },
    WorkflowStatus,
    WorkflowCancel,
    SetMode { mode: String },
    SetModel { model_id: String },
    SetEffort { effort: String },
    NewSession,
    Rewind {
        checkpoint_id: Option<String>,
        scope: Option<String>,
    },
    InitWorkspace { prompt: String },
    ReviewChanges { prompt: String },
    ListSkills,
    LoadSkill { name: String, content: String },
    LoadSkillAndPrompt {
        name: String,
        content: String,
        prompt: String,
    },
    ListPlugins,
    ActivatePlugin {
        name: String,
        prompt: Option<String>,
    },
    ListHooks,
    McpStatus,
    McpPrompt {
        server_id: String,
        prompt_name: String,
        raw_args: String,
        positional_args: Vec<String>,
    },
    GuideSelfDiagnosis { topic: Option<String> },
    SideQuestion { question: String },
    Economizer {
        subcommand: String,
        args: Vec<String>,
    },
    OptimizePrompt { raw_prompt: String },
    ExportSession,
    SetPermission { mode: String },
    Replay { arg: Option<String> },
    TokenWeather,
    Undo { target_id: Option<String> },
    Redo,
    ForkSession { title: Option<String> },
    ExpandedPrompt {
        command_name: String,
        source: String,
        prompt: String,
    },
    Error { message: String },
}

pub const BUILTIN_COMMANDS: &[(&str, &str)] = &[
    ("help", "List available built-in, workspace, and skill slash commands"),
    ("compact", "Compact conversation context (use '/compact force' to force Phase 2 summary)"),
    ("goal", "Start iterative Goal Mode build/verify/fix loop for an objective"),
    ("workflow", "Plan and run a multi-stage dynamic workflow DAG ('/workflow <task>', '/workflow status', '/workflow cancel')"),
    ("plan", "Switch session into read-only planning mode"),
    ("mode", "Switch agent mode (build, plan, explore, ask, goal)"),
    ("model", "Switch active model ID for subsequent turns"),
    ("effort", "Set reasoning effort (default, disabled, low, medium, high, extra_high)"),
    ("new", "Start a fresh conversation session"),
    ("rewind", "Rewind workspace to a previous turn checkpoint"),
    ("init", "Inspect repository and generate project architecture guide / AGENTS.md"),
    ("review", "Review uncommitted workspace diff for bugs and security issues"),
    ("skills", "List discovered workspace and built-in plugin skills"),
    ("skill", "Load a workspace or built-in skill into the active turn context"),
    ("plugins", "List built-in official plugins, safety core, and workspace plugins"),
    ("hooks", "List registered lifecycle hooks and recent hook audit events"),
    ("mcp", "Display configured MCP servers, health diagnostics, and live tool status"),
    ("side", "Ask an ephemeral side question without mutating main history"),
    ("btw", "Alias for /side: ask an ephemeral side question off the main timeline"),
    ("economizer", "Inspect/manage Token Optimizer (status, explain, microskills, forget, toolprune, untool, config)"),
    ("optimize", "Optimize a coding prompt locally within word budget while preserving @mentions"),
    ("export", "Export current session transcript as Markdown"),
    ("permission", "Configure approval policy (ask, session, full, readonly)"),
    ("replay", "Inspect turn file edits step-by-step ('/replay [step|prev|next|close|<n>]')"),
    ("weather", "Show 12-turn context window forecast, 8-level sparkline, and token usage trend"),
    ("undo", "Stage a reversible undo to a prior turn ('/undo [turn_id]')"),
    ("redo", "Redo/clear the staged undo and restore workspace + conversation state"),
    ("fork", "Fork the current session into a new child session preserving transcript history"),
];

/// Splits command arguments respecting single/double quotes.
pub fn split_positional_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => {
                quote = None;
            }
            Some(_) => current.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
            }
            None if c.is_whitespace() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            None if c == '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            None => current.push(c),
        }
    }

    if !current.is_empty() {
        args.push(current);
    }
    args
}

/// Parses a `/command ...` input string if it begins with a slash command token.
pub fn parse_slash_command(input: &str) -> Option<ParsedSlashCommand> {
    let trimmed = input.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let after_slash = &trimmed[1..];
    if after_slash.is_empty() || after_slash.starts_with('/') || after_slash.starts_with(' ') {
        return None;
    }

    let mut split_idx = after_slash.len();
    for (idx, ch) in after_slash.char_indices() {
        if ch.is_whitespace() {
            split_idx = idx;
            break;
        }
    }

    let name = after_slash[..split_idx].to_ascii_lowercase();
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':')
    {
        return None;
    }

    let raw_args = after_slash[split_idx..].trim().to_string();
    let positional_args = split_positional_args(&raw_args);

    Some(ParsedSlashCommand {
        name,
        raw_args,
        positional_args,
    })
}

/// Expands `$ARGUMENTS` and `$1..$N` placeholders inside a custom command markdown template.
pub fn expand_command_template(template: &str, raw_args: &str, positional: &[String]) -> String {
    let had_arguments_placeholder = template.contains("$ARGUMENTS");
    let mut had_positional_placeholder = false;

    let mut out = template.to_string();
    // Replace positional arguments from highest index down to avoid $1 matching prefix of $10
    for idx in (1..=positional.len()).rev() {
        let token = format!("${idx}");
        if out.contains(&token) {
            had_positional_placeholder = true;
            out = out.replace(&token, &positional[idx - 1]);
        }
    }

    // Clear any remaining unfulfilled positional markers like $2 if fewer args were given
    // only if they are explicitly referenced up to $9
    for idx in (positional.len() + 1)..=9 {
        let token = format!("${idx}");
        if out.contains(&token) {
            had_positional_placeholder = true;
            out = out.replace(&token, "");
        }
    }

    if had_arguments_placeholder {
        out = out.replace("$ARGUMENTS", raw_args);
    } else if !had_positional_placeholder && !raw_args.is_empty() {
        out.push_str("\n\n");
        out.push_str(raw_args);
    }

    neutralize_prompt_injection_markers(out.trim())
}

#[derive(Debug, Clone)]
struct CustomWorkspaceCommand {
    meta: SlashCommandMeta,
    template: String,
}

fn scan_commands_dir(
    dir: &Path,
    source_label: &str,
    map: &mut BTreeMap<String, CustomWorkspaceCommand>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    for entry_res in entries {
        let Ok(entry) = entry_res else { continue };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_md = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if !is_md {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let parsed = parse_skill_frontmatter(&raw);
        let raw_name = parsed
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(stem);
        let name = raw_name.trim_start_matches('/').to_ascii_lowercase();
        let desc = parsed
            .description
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| format!("Custom {source_label} command /{name}"));

        let cmd = CustomWorkspaceCommand {
            meta: SlashCommandMeta {
                name: name.clone(),
                description: neutralize_prompt_injection_markers(&desc),
                source: source_label.to_string(),
            },
            template: parsed.body,
        };
        map.insert(name, cmd.clone());
        let stem_key = stem.to_ascii_lowercase();
        map.entry(stem_key).or_insert(cmd);
    }
}

fn scan_custom_commands_with_extra_dirs(
    workspace_root: &Path,
    extra_command_dirs: &[PathBuf],
) -> BTreeMap<String, CustomWorkspaceCommand> {
    let mut map = BTreeMap::new();
    for dir in extra_command_dirs {
        scan_commands_dir(dir, "user", &mut map);
    }
    scan_commands_dir(
        &workspace_root.join(".androidcode").join("commands"),
        "workspace",
        &mut map,
    );
    map
}

#[derive(Debug, Default, Clone)]
pub struct SlashCommandRegistry;

impl SlashCommandRegistry {
    pub fn new() -> Self {
        Self
    }

    pub fn list_all(&self, workspace_root: &Path) -> Vec<SlashCommandMeta> {
        self.list_all_with_overrides(
            workspace_root,
            &[],
            &BTreeSet::new(),
            &[],
            &BTreeSet::new(),
        )
    }

    pub fn list_all_with_overrides(
        &self,
        workspace_root: &Path,
        extra_skill_dirs: &[PathBuf],
        disabled_skills: &BTreeSet<String>,
        extra_command_dirs: &[PathBuf],
        disabled_commands: &BTreeSet<String>,
    ) -> Vec<SlashCommandMeta> {
        let mut out = Vec::new();
        for &(name, desc) in BUILTIN_COMMANDS {
            if disabled_commands.contains(name) {
                continue;
            }
            out.push(SlashCommandMeta {
                name: name.to_string(),
                description: desc.to_string(),
                source: "builtin".to_string(),
            });
        }

        let mut seen_custom = BTreeSet::new();
        let custom = scan_custom_commands_with_extra_dirs(workspace_root, extra_command_dirs);
        for cmd in custom.into_values() {
            let key = cmd.meta.name.to_ascii_lowercase();
            if disabled_commands.contains(&key) || !seen_custom.insert(key) {
                continue;
            }
            out.push(cmd.meta);
        }

        let mut skill_dirs = PluginHookEngine::discover(workspace_root, None).plugin_skill_dirs();
        for d in extra_skill_dirs {
            if !skill_dirs.iter().any(|existing| existing == d) {
                skill_dirs.push(d.clone());
            }
        }
        for skill in scan_skills_with_extra_dirs(workspace_root, &skill_dirs) {
            if disabled_skills.contains(&skill.name.trim().to_ascii_lowercase()) {
                continue;
            }
            out.push(SlashCommandMeta {
                name: format!("skill:{}", skill.name),
                description: skill.description,
                source: "skill".to_string(),
            });
        }

        out
    }

    pub fn resolve(&self, workspace_root: &Path, input: &str) -> Option<SlashCommandAction> {
        self.resolve_with_overrides(
            workspace_root,
            input,
            &[],
            &BTreeSet::new(),
            &[],
            &BTreeSet::new(),
        )
    }

    pub fn resolve_with_skills(
        &self,
        workspace_root: &Path,
        input: &str,
        extra_skill_dirs: &[PathBuf],
        disabled_skills: &BTreeSet<String>,
    ) -> Option<SlashCommandAction> {
        self.resolve_with_overrides(
            workspace_root,
            input,
            extra_skill_dirs,
            disabled_skills,
            &[],
            &BTreeSet::new(),
        )
    }

    pub fn resolve_with_overrides(
        &self,
        workspace_root: &Path,
        input: &str,
        extra_skill_dirs: &[PathBuf],
        disabled_skills: &BTreeSet<String>,
        extra_command_dirs: &[PathBuf],
        disabled_commands: &BTreeSet<String>,
    ) -> Option<SlashCommandAction> {
        let parsed = parse_slash_command(input)?;

        if disabled_commands.contains(&parsed.name) {
            return Some(SlashCommandAction::Error {
                message: format!("Command '/{}' is currently disabled.", parsed.name),
            });
        }

        // Check built-in commands first
        if let Some(action) = self.resolve_builtin(
            workspace_root,
            &parsed,
            extra_skill_dirs,
            disabled_skills,
            extra_command_dirs,
            disabled_commands,
        ) {
            return Some(action);
        }

        // Check `skill:<name>` shorthand
        if let Some(skill_name) = parsed.name.strip_prefix("skill:") {
            let norm = skill_name.trim().to_ascii_lowercase();
            if disabled_skills.contains(&norm) {
                return Some(SlashCommandAction::Error {
                    message: format!("Skill '{skill_name}' is currently disabled."),
                });
            }
            let mut extra_dirs = PluginHookEngine::discover(workspace_root, None).plugin_skill_dirs();
            extra_dirs.extend(extra_skill_dirs.iter().cloned());
            return match load_skill_content_with_extra_dirs(workspace_root, skill_name, &extra_dirs)
            {
                Ok(content) => Some(SlashCommandAction::LoadSkill {
                    name: skill_name.to_string(),
                    content,
                }),
                Err(msg) => Some(SlashCommandAction::Error { message: msg }),
            };
        }

        // Check `/<server>:<prompt>` MCP prompt dispatch
        if let Some((server_id, prompt_name)) = parsed.name.split_once(':') {
            if !server_id.is_empty() && !prompt_name.is_empty() {
                return Some(SlashCommandAction::McpPrompt {
                    server_id: server_id.to_string(),
                    prompt_name: prompt_name.to_string(),
                    raw_args: parsed.raw_args,
                    positional_args: parsed.positional_args,
                });
            }
        }

        // Check user & `.androidcode/commands/<name>.md`
        let custom = scan_custom_commands_with_extra_dirs(workspace_root, extra_command_dirs);
        if let Some(cmd) = custom.get(&parsed.name) {
            if disabled_commands.contains(&cmd.meta.name.to_ascii_lowercase()) {
                return Some(SlashCommandAction::Error {
                    message: format!("Command '/{}' is currently disabled.", cmd.meta.name),
                });
            }
            let expanded = expand_command_template(
                &cmd.template,
                &parsed.raw_args,
                &parsed.positional_args,
            );
            return Some(SlashCommandAction::ExpandedPrompt {
                command_name: cmd.meta.name.clone(),
                source: cmd.meta.source.clone(),
                prompt: expanded,
            });
        }

        Some(SlashCommandAction::Error {
            message: format!("Unknown slash command '/{}'. Run /help to list commands.", parsed.name),
        })
    }

    fn resolve_builtin(
        &self,
        workspace_root: &Path,
        parsed: &ParsedSlashCommand,
        extra_skill_dirs: &[PathBuf],
        disabled_skills: &BTreeSet<String>,
        extra_command_dirs: &[PathBuf],
        disabled_commands: &BTreeSet<String>,
    ) -> Option<SlashCommandAction> {
        match parsed.name.as_str() {
            "help" => {
                let list = self.list_all_with_overrides(
                    workspace_root,
                    extra_skill_dirs,
                    disabled_skills,
                    extra_command_dirs,
                    disabled_commands,
                );
                let mut text = String::from("Available slash commands:\n");
                for c in list {
                    text.push_str(&format!("- /{} [{}]: {}\n", c.name, c.source, c.description));
                }
                Some(SlashCommandAction::Help { text })
            }
            "compact" => {
                let force = parsed.raw_args.eq_ignore_ascii_case("force")
                    || parsed.raw_args.eq_ignore_ascii_case("--force");
                Some(SlashCommandAction::Compact { force })
            }
            "goal" => {
                if parsed.raw_args.is_empty() {
                    Some(SlashCommandAction::Error {
                        message: "Usage: /goal <objective>".into(),
                    })
                } else {
                    Some(SlashCommandAction::Goal {
                        objective: parsed.raw_args.clone(),
                    })
                }
            }
            "workflow" => {
                let raw = parsed.raw_args.trim();
                if raw.is_empty() || raw.eq_ignore_ascii_case("status") {
                    Some(SlashCommandAction::WorkflowStatus)
                } else if raw.eq_ignore_ascii_case("cancel") || raw.eq_ignore_ascii_case("stop") {
                    Some(SlashCommandAction::WorkflowCancel)
                } else if let Some(json_tail) = raw.strip_prefix("--json") {
                    let trimmed_json = json_tail.trim();
                    if trimmed_json.is_empty() {
                        Some(SlashCommandAction::Error {
                            message: "Usage: /workflow --json <WorkflowSpec JSON>".into(),
                        })
                    } else {
                        Some(SlashCommandAction::WorkflowRunJson {
                            spec_json: trimmed_json.to_string(),
                        })
                    }
                } else if raw.starts_with('{') {
                    Some(SlashCommandAction::WorkflowRunJson {
                        spec_json: raw.to_string(),
                    })
                } else {
                    Some(SlashCommandAction::WorkflowRun {
                        task: raw.to_string(),
                    })
                }
            }
            "plan" => Some(SlashCommandAction::SetMode {
                mode: "plan".to_string(),
            }),
            "mode" => {
                let mode = parsed
                    .positional_args
                    .first()
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                match mode.as_str() {
                    "build" | "plan" | "explore" | "ask" | "goal" => {
                        Some(SlashCommandAction::SetMode { mode })
                    }
                    _ => Some(SlashCommandAction::Error {
                        message: "Usage: /mode <build|plan|explore|ask|goal>".into(),
                    }),
                }
            }
            "model" => {
                if parsed.raw_args.is_empty() {
                    Some(SlashCommandAction::Error {
                        message: "Usage: /model <model-id>".into(),
                    })
                } else {
                    Some(SlashCommandAction::SetModel {
                        model_id: parsed.raw_args.clone(),
                    })
                }
            }
            "effort" => {
                let effort = parsed
                    .positional_args
                    .first()
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                match effort.as_str() {
                    "default" | "disabled" | "off" | "low" | "medium" | "high" | "extra_high" => {
                        Some(SlashCommandAction::SetEffort { effort })
                    }
                    "extra-high" | "xhigh" | "max" => Some(SlashCommandAction::SetEffort {
                        effort: "extra_high".to_string(),
                    }),
                    _ => Some(SlashCommandAction::Error {
                        message: "Usage: /effort <default|disabled|low|medium|high|extra_high>"
                            .into(),
                    }),
                }
            }
            "new" => Some(SlashCommandAction::NewSession),
            "rewind" => {
                let first = parsed.positional_args.first().cloned();
                let second = parsed.positional_args.get(1).cloned();
                let (checkpoint_id, scope) = match (first, second) {
                    (Some(a), Some(b)) => (Some(a), Some(b.to_ascii_lowercase())),
                    (Some(a), None)
                        if matches!(
                            a.to_ascii_lowercase().as_str(),
                            "conversation" | "workspace" | "both"
                        ) =>
                    {
                        (None, Some(a.to_ascii_lowercase()))
                    }
                    (first, second) => (first, second),
                };
                Some(SlashCommandAction::Rewind {
                    checkpoint_id,
                    scope,
                })
            }
            "init" => Some(SlashCommandAction::InitWorkspace {
                prompt: "Inspect the workspace layout, build files, and tests, then write a concise AGENTS.md documenting architecture, build commands, and conventions.".into(),
            }),
            "review" => Some(SlashCommandAction::ReviewChanges {
                prompt: if parsed.raw_args.is_empty() {
                    "Inspect git_status and git_diff in the active workspace and report concrete bugs, regressions, or security risks.".into()
                } else {
                    format!(
                        "Review uncommitted workspace changes focusing on: {}",
                        parsed.raw_args
                    )
                },
            }),
            "skills" => Some(SlashCommandAction::ListSkills),
            "skill" => {
                let Some(skill_name) = parsed.positional_args.first() else {
                    return Some(SlashCommandAction::ListSkills);
                };
                let norm = skill_name.trim().to_ascii_lowercase();
                if disabled_skills.contains(&norm) {
                    return Some(SlashCommandAction::Error {
                        message: format!("Skill '{skill_name}' is currently disabled."),
                    });
                }
                let mut extra_dirs = PluginHookEngine::discover(workspace_root, None).plugin_skill_dirs();
                extra_dirs.extend(extra_skill_dirs.iter().cloned());
                match load_skill_content_with_extra_dirs(workspace_root, skill_name, &extra_dirs) {
                    Ok(content) => {
                        let remainder = parsed
                            .raw_args
                            .strip_prefix(skill_name.as_str())
                            .map(str::trim)
                            .unwrap_or("");
                        if parsed.positional_args.len() > 1 && !remainder.is_empty() {
                            Some(SlashCommandAction::LoadSkillAndPrompt {
                                name: skill_name.clone(),
                                content,
                                prompt: remainder.to_string(),
                            })
                        } else {
                            Some(SlashCommandAction::LoadSkill {
                                name: skill_name.clone(),
                                content,
                            })
                        }
                    }
                    Err(msg) => Some(SlashCommandAction::Error { message: msg }),
                }
            }
            "plugins" => Some(SlashCommandAction::ListPlugins),
            "plugin" => {
                let Some(plugin_name) = parsed.positional_args.first() else {
                    return Some(SlashCommandAction::ListPlugins);
                };
                let remainder = parsed
                    .raw_args
                    .strip_prefix(plugin_name.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                Some(SlashCommandAction::ActivatePlugin {
                    name: plugin_name.clone(),
                    prompt: remainder,
                })
            }
            "guide" => Some(SlashCommandAction::GuideSelfDiagnosis {
                topic: (!parsed.raw_args.is_empty()).then(|| parsed.raw_args.clone()),
            }),
            "hooks" => Some(SlashCommandAction::ListHooks),
            "mcp" => Some(SlashCommandAction::McpStatus),
            "side" | "btw" => {
                if parsed.raw_args.is_empty() {
                    Some(SlashCommandAction::Error {
                        message: "Usage: /side <question> (or /btw <question>)".into(),
                    })
                } else {
                    Some(SlashCommandAction::SideQuestion {
                        question: parsed.raw_args.clone(),
                    })
                }
            }
            "economizer" => {
                let sub = parsed
                    .positional_args
                    .first()
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_else(|| "status".to_string());
                let rest: Vec<String> = parsed.positional_args.iter().skip(1).cloned().collect();
                match sub.as_str() {
                    "status" | "explain" | "microskills" | "forget" | "toolprune" | "untool"
                    | "config" => Some(SlashCommandAction::Economizer {
                        subcommand: sub,
                        args: rest,
                    }),
                    _ => Some(SlashCommandAction::Error {
                        message: "Usage: /economizer <status|explain|microskills|forget <idx>|toolprune|untool <name>|config>".into(),
                    }),
                }
            }
            "optimize" => {
                if parsed.raw_args.is_empty() {
                    Some(SlashCommandAction::Error {
                        message: "Usage: /optimize <prompt text>".into(),
                    })
                } else {
                    Some(SlashCommandAction::OptimizePrompt {
                        raw_prompt: parsed.raw_args.clone(),
                    })
                }
            }
            "export" => Some(SlashCommandAction::ExportSession),
            "permission" => {
                let mode = parsed
                    .positional_args
                    .first()
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                match mode.as_str() {
                    "ask" | "session" => Some(SlashCommandAction::SetPermission { mode }),
                    "full" | "full_access" | "full-access" | "auto" => {
                        Some(SlashCommandAction::SetPermission {
                            mode: "full".to_string(),
                        })
                    }
                    "readonly" | "read_only" | "read-only" => {
                        Some(SlashCommandAction::SetPermission {
                            mode: "readonly".to_string(),
                        })
                    }
                    _ => Some(SlashCommandAction::Error {
                        message: "Usage: /permission <ask|session|full|readonly>".into(),
                    }),
                }
            }
            "replay" => Some(SlashCommandAction::Replay {
                arg: parsed.positional_args.first().cloned(),
            }),
            "weather" => Some(SlashCommandAction::TokenWeather),
            "undo" => Some(SlashCommandAction::Undo {
                target_id: parsed.positional_args.first().cloned(),
            }),
            "redo" => Some(SlashCommandAction::Redo),
            "fork" => Some(SlashCommandAction::ForkSession {
                title: (!parsed.raw_args.is_empty()).then(|| parsed.raw_args.clone()),
            }),
            _ => None,
        }
    }
}
