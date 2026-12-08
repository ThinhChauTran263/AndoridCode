//! Built-in slash commands (16 core commands) and custom `.androidcode/commands/*.md`
//! loader with `$ARGUMENTS` and `$1..$N` expansion.

use std::collections::BTreeMap;
use std::path::Path;

use ac_sandbox::neutralize_prompt_injection_markers;
use serde::{Deserialize, Serialize};

use crate::skills::{load_skill_content, parse_skill_frontmatter, scan_skills};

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
    SetMode { mode: String },
    SetModel { model_id: String },
    SetEffort { effort: String },
    NewSession,
    Rewind { checkpoint_id: Option<String> },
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
    ListHooks,
    McpStatus,
    SideQuestion { question: String },
    ExportSession,
    SetPermission { mode: String },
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
    ("plan", "Switch session into read-only planning mode"),
    ("mode", "Switch agent mode (build, plan, explore, ask, goal)"),
    ("model", "Switch active model ID for subsequent turns"),
    ("effort", "Set reasoning effort (disabled, low, medium, high)"),
    ("new", "Start a fresh conversation session"),
    ("rewind", "Rewind workspace to a previous turn checkpoint"),
    ("init", "Inspect repository and generate project architecture guide / AGENTS.md"),
    ("review", "Review uncommitted workspace diff for bugs and security issues"),
    ("skills", "List discovered workspace SKILL.md files and active skills"),
    ("skill", "Load a workspace SKILL.md into the active turn context"),
    ("plugins", "List discovered plugins and built-in safety extensions"),
    ("hooks", "List registered lifecycle hooks and recent hook audit events"),
    ("mcp", "Display configured MCP servers, health diagnostics, and live tool status"),
    ("side", "Ask an ephemeral side question without mutating main history"),
    ("export", "Export current session transcript as Markdown"),
    ("permission", "Configure shell approval policy (ask, session, readonly)"),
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

fn scan_custom_commands(workspace_root: &Path) -> BTreeMap<String, CustomWorkspaceCommand> {
    let mut map = BTreeMap::new();
    let dir = workspace_root.join(".androidcode").join("commands");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return map;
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
        let name = stem.to_ascii_lowercase();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let parsed = parse_skill_frontmatter(&raw);
        let desc = parsed
            .description
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| format!("Custom workspace command /{name}"));

        map.insert(
            name.clone(),
            CustomWorkspaceCommand {
                meta: SlashCommandMeta {
                    name,
                    description: neutralize_prompt_injection_markers(&desc),
                    source: "workspace".to_string(),
                },
                template: parsed.body,
            },
        );
    }
    map
}

#[derive(Debug, Default, Clone)]
pub struct SlashCommandRegistry;

impl SlashCommandRegistry {
    pub fn new() -> Self {
        Self
    }

    pub fn list_all(&self, workspace_root: &Path) -> Vec<SlashCommandMeta> {
        let mut out = Vec::new();
        for &(name, desc) in BUILTIN_COMMANDS {
            out.push(SlashCommandMeta {
                name: name.to_string(),
                description: desc.to_string(),
                source: "builtin".to_string(),
            });
        }

        let custom = scan_custom_commands(workspace_root);
        for cmd in custom.into_values() {
            out.push(cmd.meta);
        }

        for skill in scan_skills(workspace_root) {
            out.push(SlashCommandMeta {
                name: format!("skill:{}", skill.name),
                description: skill.description,
                source: "skill".to_string(),
            });
        }

        out
    }

    pub fn resolve(&self, workspace_root: &Path, input: &str) -> Option<SlashCommandAction> {
        let parsed = parse_slash_command(input)?;

        // Check custom workspace commands first if name is not a reserved builtin
        if let Some(action) = self.resolve_builtin(workspace_root, &parsed) {
            return Some(action);
        }

        // Check `skill:<name>` shorthand
        if let Some(skill_name) = parsed.name.strip_prefix("skill:") {
            return match load_skill_content(workspace_root, skill_name) {
                Ok(content) => Some(SlashCommandAction::LoadSkill {
                    name: skill_name.to_string(),
                    content,
                }),
                Err(msg) => Some(SlashCommandAction::Error { message: msg }),
            };
        }

        // Check `.androidcode/commands/<name>.md`
        let custom = scan_custom_commands(workspace_root);
        if let Some(cmd) = custom.get(&parsed.name) {
            let expanded = expand_command_template(
                &cmd.template,
                &parsed.raw_args,
                &parsed.positional_args,
            );
            return Some(SlashCommandAction::ExpandedPrompt {
                command_name: parsed.name,
                source: "workspace".to_string(),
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
    ) -> Option<SlashCommandAction> {
        match parsed.name.as_str() {
            "help" => {
                let list = self.list_all(workspace_root);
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
                    "disabled" | "off" | "low" | "medium" | "high" => {
                        Some(SlashCommandAction::SetEffort { effort })
                    }
                    _ => Some(SlashCommandAction::Error {
                        message: "Usage: /effort <disabled|low|medium|high>".into(),
                    }),
                }
            }
            "new" => Some(SlashCommandAction::NewSession),
            "rewind" => Some(SlashCommandAction::Rewind {
                checkpoint_id: parsed.positional_args.first().cloned(),
            }),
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
                match load_skill_content(workspace_root, skill_name) {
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
            "hooks" => Some(SlashCommandAction::ListHooks),
            "mcp" => Some(SlashCommandAction::McpStatus),
            "side" => {
                if parsed.raw_args.is_empty() {
                    Some(SlashCommandAction::Error {
                        message: "Usage: /side <question>".into(),
                    })
                } else {
                    Some(SlashCommandAction::SideQuestion {
                        question: parsed.raw_args.clone(),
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
                    "ask" | "session" | "readonly" => Some(SlashCommandAction::SetPermission { mode }),
                    _ => Some(SlashCommandAction::Error {
                        message: "Usage: /permission <ask|session|readonly>".into(),
                    }),
                }
            }
            _ => None,
        }
    }
}
