//! Pure-Rust port of OpenCode's 26-formatter language/extension & config-file
//! matcher (`packages/core/src/formatter/builtins.ts`, `formatter.ts`, and
//! `config/plugin/formatter.ts`).
//!
//! Covers all 26 built-in formatters across 25+ languages in exact upstream priority
//! order, including config-file / manifest / CLI-probe activation rules (`prettier`,
//! `oxfmt`, `biome`, `clang-format`, `ruff`, `air`, `uv`, `ocamlformat`, `pint`),
//! Node `path.extname` extension matching, layered config overrides, and `$FILE`
//! argument substitution.

#![forbid(unsafe_code)]

use crate::js;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Web language extensions shared by `prettier` and `biome`.
pub const WEB_EXTENSIONS: &[&str] = &[
    ".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts", ".html", ".htm", ".css", ".scss",
    ".sass", ".less", ".vue", ".svelte", ".json", ".jsonc", ".yaml", ".yml", ".toml", ".xml", ".md",
    ".mdx", ".graphql", ".gql",
];

struct BuiltinSpec {
    name: &'static str,
    extensions: &'static [&'static str],
    env: &'static [(&'static str, &'static str)],
    simple_args: Option<&'static [&'static str]>,
}

const BUN_ENV: &[(&str, &str)] = &[("BUN_BE_BUN", "1")];

const CATALOG: &[BuiltinSpec] = &[
    BuiltinSpec {
        name: "gofmt",
        extensions: &[".go"],
        env: &[],
        simple_args: Some(&["-w", "$FILE"]),
    },
    BuiltinSpec {
        name: "mix",
        extensions: &[".ex", ".exs", ".eex", ".heex", ".leex", ".neex", ".sface"],
        env: &[],
        simple_args: Some(&["format", "$FILE"]),
    },
    BuiltinSpec {
        name: "oxfmt",
        extensions: &[".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts"],
        env: BUN_ENV,
        simple_args: None,
    },
    BuiltinSpec {
        name: "prettier",
        extensions: WEB_EXTENSIONS,
        env: BUN_ENV,
        simple_args: None,
    },
    BuiltinSpec {
        name: "biome",
        extensions: WEB_EXTENSIONS,
        env: BUN_ENV,
        simple_args: None,
    },
    BuiltinSpec {
        name: "zig",
        extensions: &[".zig", ".zon"],
        env: &[],
        simple_args: Some(&["fmt", "$FILE"]),
    },
    BuiltinSpec {
        name: "clang-format",
        extensions: &[
            ".c", ".cc", ".cpp", ".cxx", ".c++", ".h", ".hh", ".hpp", ".hxx", ".h++", ".ino", ".C",
            ".H",
        ],
        env: &[],
        simple_args: None,
    },
    BuiltinSpec {
        name: "ktlint",
        extensions: &[".kt", ".kts"],
        env: &[],
        simple_args: Some(&["-F", "$FILE"]),
    },
    BuiltinSpec {
        name: "ruff",
        extensions: &[".py", ".pyi"],
        env: &[],
        simple_args: None,
    },
    BuiltinSpec {
        name: "air",
        extensions: &[".R"],
        env: &[],
        simple_args: None,
    },
    BuiltinSpec {
        name: "uv",
        extensions: &[".py", ".pyi"],
        env: &[],
        simple_args: None,
    },
    BuiltinSpec {
        name: "rubocop",
        extensions: &[".rb", ".rake", ".gemspec", ".ru"],
        env: &[],
        simple_args: Some(&["--autocorrect", "$FILE"]),
    },
    BuiltinSpec {
        name: "standardrb",
        extensions: &[".rb", ".rake", ".gemspec", ".ru"],
        env: &[],
        simple_args: Some(&["--fix", "$FILE"]),
    },
    BuiltinSpec {
        name: "htmlbeautifier",
        extensions: &[".erb", ".html.erb"],
        env: &[],
        simple_args: Some(&["$FILE"]),
    },
    BuiltinSpec {
        name: "dart",
        extensions: &[".dart"],
        env: &[],
        simple_args: Some(&["format", "$FILE"]),
    },
    BuiltinSpec {
        name: "ocamlformat",
        extensions: &[".ml", ".mli"],
        env: &[],
        simple_args: None,
    },
    BuiltinSpec {
        name: "terraform",
        extensions: &[".tf", ".tfvars"],
        env: &[],
        simple_args: Some(&["fmt", "$FILE"]),
    },
    BuiltinSpec {
        name: "latexindent",
        extensions: &[".tex"],
        env: &[],
        simple_args: Some(&["-w", "-s", "$FILE"]),
    },
    BuiltinSpec {
        name: "gleam",
        extensions: &[".gleam"],
        env: &[],
        simple_args: Some(&["format", "$FILE"]),
    },
    BuiltinSpec {
        name: "shfmt",
        extensions: &[".sh", ".bash"],
        env: &[],
        simple_args: Some(&["-w", "$FILE"]),
    },
    BuiltinSpec {
        name: "nixfmt",
        extensions: &[".nix"],
        env: &[],
        simple_args: Some(&["$FILE"]),
    },
    BuiltinSpec {
        name: "rustfmt",
        extensions: &[".rs"],
        env: &[],
        simple_args: Some(&["$FILE"]),
    },
    BuiltinSpec {
        name: "pint",
        extensions: &[".php"],
        env: &[],
        simple_args: None,
    },
    BuiltinSpec {
        name: "ormolu",
        extensions: &[".hs"],
        env: &[],
        simple_args: Some(&["-i", "$FILE"]),
    },
    BuiltinSpec {
        name: "cljfmt",
        extensions: &[".clj", ".cljs", ".cljc", ".edn"],
        env: &[],
        simple_args: Some(&["fix", "--quiet", "$FILE"]),
    },
    BuiltinSpec {
        name: "dfmt",
        extensions: &[".d"],
        env: &[],
        simple_args: Some(&["-i", "$FILE"]),
    },
];

/// Static catalog descriptor for a built-in formatter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltinDescriptor {
    pub name: String,
    pub extensions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<BTreeMap<String, String>>,
}

/// Output captured from a CLI help/capability probe (e.g. `air --help`, `uv format --help`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandProbeResult {
    pub exit_code: i32,
    pub stdout: String,
}

/// Pure filesystem/environment snapshot used to evaluate built-in formatter activation rules.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeEnv {
    #[serde(default)]
    pub executables: BTreeMap<String, String>,
    #[serde(default)]
    pub npm_bins: BTreeMap<String, String>,
    #[serde(default)]
    pub found_up: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub json_files: BTreeMap<String, Value>,
    #[serde(default)]
    pub text_files: BTreeMap<String, String>,
    #[serde(default)]
    pub command_probes: BTreeMap<String, CommandProbeResult>,
}

/// A single formatter override inside a configuration layer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatterConfigEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Vec<String>>,
}

/// One configuration layer (ordered from lowest to highest precedence).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FormatterConfigLayer {
    Toggle(bool),
    Entries(BTreeMap<String, FormatterConfigEntry>),
}

/// Resolved formatter invocation ready to execute on a target file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchedFormatter {
    pub name: String,
    pub command: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<BTreeMap<String, String>>,
}

fn is_primitive_marker(o: &Map<String, Value>) -> bool {
    if o.len() != 1 {
        return false;
    }
    o.keys()
        .next()
        .is_some_and(|k| matches!(k.as_str(), "$undefined" | "$num" | "$bigint" | "$utf16"))
}

fn as_js_record(v: &Value) -> Option<&Map<String, Value>> {
    let Value::Object(o) = v else {
        return None;
    };
    if is_primitive_marker(o) {
        return None;
    }
    Some(o)
}

fn parse_array_index(key: &str) -> Option<u32> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) {
        return None;
    }
    if !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let parsed = key.parse::<u32>().ok()?;
    (parsed != u32::MAX).then_some(parsed)
}

fn sort_js_object_keys(map: Map<String, Value>) -> Map<String, Value> {
    let mut indices: Vec<(u32, String, Value)> = Vec::new();
    let mut strings: Vec<(String, Value)> = Vec::new();
    for (k, v) in map {
        if let Some(idx) = parse_array_index(&k) {
            indices.push((idx, k, v));
        } else {
            strings.push((k, v));
        }
    }
    indices.sort_by_key(|(idx, _, _)| *idx);
    let mut out = Map::with_capacity(indices.len() + strings.len());
    for (_, k, v) in indices {
        out.insert(k, v);
    }
    for (k, v) in strings {
        out.insert(k, v);
    }
    out
}

fn js_truthy(v: Option<&Value>) -> bool {
    let Some(v) = v else {
        return false;
    };
    if js::is_undefined(v) {
        return false;
    }
    if let Some(n) = js::as_number(v) {
        return n != 0.0 && !n.is_nan();
    }
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Object(o) if o.len() == 1 && o.contains_key("$bigint") => {
            o.get("$bigint").and_then(Value::as_str).is_some_and(|s| s != "0")
        }
        Value::Object(o) if o.len() == 1 && o.contains_key("$utf16") => o
            .get("$utf16")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty()),
        _ => true,
    }
}

fn has_record_key_ref(input: &Value, field: &str, key: &str) -> bool {
    let Some(obj) = as_js_record(input) else {
        return false;
    };
    let Some(nested) = obj.get(field) else {
        return false;
    };
    as_js_record(nested).is_some_and(|m| m.contains_key(key))
}

fn has_dependency_ref(input: &Value, dependency: &str) -> bool {
    has_record_key_ref(input, "dependencies", dependency)
        || has_record_key_ref(input, "devDependencies", dependency)
}

fn path_extension_str(filepath: &str) -> &str {
    let bytes = filepath.as_bytes();
    let mut end = bytes.len();
    while end > 0 && (bytes[end - 1] == b'/' || bytes[end - 1] == b'\\') {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && bytes[start - 1] != b'/' && bytes[start - 1] != b'\\' {
        start -= 1;
    }
    let base = &filepath[start..end];
    if base.is_empty() || base == "." || base == ".." {
        return "";
    }
    let Some(last_dot) = base.rfind('.') else {
        return "";
    };
    if last_dot == 0 {
        return "";
    }
    &base[last_dot..]
}

fn substitute_one(arg: &str, filepath: &str) -> String {
    let Some(idx) = arg.find("$FILE") else {
        return arg.to_string();
    };
    let mut out = String::with_capacity(arg.len() - 5 + filepath.len());
    out.push_str(&arg[..idx]);
    out.push_str(filepath);
    out.push_str(&arg[idx + 5..]);
    out
}

fn eval_builtin_ref(name: &str, env: &Value) -> Result<Option<Vec<String>>, String> {
    let safe_env = as_js_record(env);

    let find_executable = |bin_name: &str| -> Option<String> {
        let map = safe_env?.get("executables").and_then(as_js_record)?;
        let s = map.get(bin_name)?.as_str()?;
        (!s.is_empty()).then(|| s.to_string())
    };
    let npm_which = |pkg_name: &str| -> Option<String> {
        let map = safe_env?.get("npmBins").and_then(as_js_record)?;
        let s = map.get(pkg_name)?.as_str()?;
        (!s.is_empty()).then(|| s.to_string())
    };
    let find_up = |target: &str| -> Vec<String> {
        let Some(map) = safe_env.and_then(|e| e.get("foundUp")).and_then(as_js_record) else {
            return Vec::new();
        };
        let Some(Value::Array(items)) = map.get(target) else {
            return Vec::new();
        };
        items
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    let read_json = |file: &str| -> Value {
        safe_env
            .and_then(|e| e.get("jsonFiles"))
            .and_then(as_js_record)
            .and_then(|m| m.get(file))
            .cloned()
            .unwrap_or_else(js::undefined)
    };
    let read_text = |file: &str| -> String {
        safe_env
            .and_then(|e| e.get("textFiles"))
            .and_then(as_js_record)
            .and_then(|m| m.get(file))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_default()
    };
    let probe_command = |key: &str| -> Option<&Value> {
        safe_env?
            .get("commandProbes")
            .and_then(as_js_record)?
            .get(key)
    };

    if let Some(spec) = CATALOG.iter().find(|s| s.name == name)
        && let Some(args) = spec.simple_args
    {
        return Ok(find_executable(name).map(|bin| {
            let mut cmd = Vec::with_capacity(1 + args.len());
            cmd.push(bin);
            cmd.extend(args.iter().map(|a| (*a).to_string()));
            cmd
        }));
    }

    match name {
        "prettier" => {
            for file in find_up("package.json") {
                if !has_dependency_ref(&read_json(&file), "prettier") {
                    continue;
                }
                if let Some(bin) = npm_which("prettier") {
                    return Ok(Some(vec![bin, "--write".to_string(), "$FILE".to_string()]));
                }
            }
            Ok(None)
        }
        "oxfmt" => {
            for file in find_up("package.json") {
                if !has_dependency_ref(&read_json(&file), "oxfmt") {
                    continue;
                }
                if let Some(bin) = npm_which("oxfmt") {
                    return Ok(Some(vec![bin, "$FILE".to_string()]));
                }
            }
            Ok(None)
        }
        "biome" => {
            let has_config = !find_up("biome.json").is_empty() || !find_up("biome.jsonc").is_empty();
            if !has_config {
                return Ok(None);
            }
            Ok(npm_which("@biomejs/biome").map(|bin| {
                vec![
                    bin,
                    "format".to_string(),
                    "--write".to_string(),
                    "$FILE".to_string(),
                ]
            }))
        }
        "clang-format" => {
            if find_up(".clang-format").is_empty() {
                return Ok(None);
            }
            Ok(find_executable("clang-format")
                .map(|bin| vec![bin, "-i".to_string(), "$FILE".to_string()]))
        }
        "ruff" => {
            let Some(bin) = find_executable("ruff") else {
                return Ok(None);
            };
            for config in ["pyproject.toml", "ruff.toml", ".ruff.toml"] {
                let found = find_up(config);
                let Some(first) = found.first() else {
                    continue;
                };
                if config != "pyproject.toml" || read_text(first).contains("[tool.ruff]") {
                    return Ok(Some(vec![bin, "format".to_string(), "$FILE".to_string()]));
                }
            }
            for dependency in ["requirements.txt", "pyproject.toml", "Pipfile"] {
                let found = find_up(dependency);
                if let Some(first) = found.first()
                    && read_text(first).contains("ruff")
                {
                    return Ok(Some(vec![bin, "format".to_string(), "$FILE".to_string()]));
                }
            }
            Ok(None)
        }
        "air" => {
            let Some(bin) = find_executable("air") else {
                return Ok(None);
            };
            let Some(output) = probe_command("air --help") else {
                return Ok(None);
            };
            if !js_truthy(Some(output)) {
                return Ok(None);
            }
            let Some(out_obj) = as_js_record(output) else {
                return Ok(None);
            };
            let exit_ok = out_obj
                .get("exitCode")
                .and_then(js::as_number)
                .is_some_and(|n| n == 0.0);
            if !exit_ok {
                return Ok(None);
            }
            let Some(stdout) = out_obj.get("stdout").and_then(Value::as_str) else {
                return Err("TypeError: output.stdout.split is not a function".to_string());
            };
            let first = stdout.split('\n').next().unwrap_or("");
            if first.contains("R language") && first.contains("formatter") {
                Ok(Some(vec![bin, "format".to_string(), "$FILE".to_string()]))
            } else {
                Ok(None)
            }
        }
        "uv" => {
            let Some(bin) = find_executable("uv") else {
                return Ok(None);
            };
            let Some(output) = probe_command("uv format --help") else {
                return Ok(None);
            };
            if !js_truthy(Some(output)) {
                return Ok(None);
            }
            let exit_ok = as_js_record(output)
                .and_then(|o| o.get("exitCode"))
                .and_then(js::as_number)
                .is_some_and(|n| n == 0.0);
            if exit_ok {
                Ok(Some(vec![
                    bin,
                    "format".to_string(),
                    "--".to_string(),
                    "$FILE".to_string(),
                ]))
            } else {
                Ok(None)
            }
        }
        "ocamlformat" => {
            if find_up(".ocamlformat").is_empty() {
                return Ok(None);
            }
            Ok(find_executable("ocamlformat")
                .map(|bin| vec![bin, "-i".to_string(), "$FILE".to_string()]))
        }
        "pint" => {
            for file in find_up("composer.json") {
                let doc = read_json(&file);
                if has_record_key_ref(&doc, "require", "laravel/pint")
                    || has_record_key_ref(&doc, "require-dev", "laravel/pint")
                {
                    return Ok(Some(vec![
                        "./vendor/bin/pint".to_string(),
                        "$FILE".to_string(),
                    ]));
                }
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

enum ResolvedLayers {
    None,
    Bool(bool),
    Map(Map<String, Value>),
}

fn resolve_layers_inner(layers: &Value) -> Result<ResolvedLayers, String> {
    let items: &[Value] = match layers {
        Value::Array(arr) => arr.as_slice(),
        Value::String(_) => &[],
        Value::Object(o) if o.len() == 1 && o.contains_key("$utf16") => &[],
        _ => return Err("TypeError: layers is not iterable".to_string()),
    };

    let mut result = ResolvedLayers::None;
    for layer in items {
        if layer.is_null() || js::is_undefined(layer) {
            continue;
        }
        if let Value::Bool(b) = layer {
            result = ResolvedLayers::Bool(*b);
            continue;
        }
        let Some(layer_obj) = as_js_record(layer) else {
            continue;
        };
        let mut base = match result {
            ResolvedLayers::Map(m) => m,
            ResolvedLayers::None | ResolvedLayers::Bool(_) => Map::new(),
        };
        let sorted_layer = sort_js_object_keys(layer_obj.clone());
        for (name, item) in sorted_layer {
            let Some(item_obj) = as_js_record(&item) else {
                continue;
            };
            let prev_obj = base.get(&name).and_then(as_js_record).cloned();
            let mut merged_env = Map::new();
            if let Some(prev_env) = prev_obj
                .as_ref()
                .and_then(|p| p.get("environment"))
                .and_then(as_js_record)
            {
                for (ek, ev) in sort_js_object_keys(prev_env.clone()) {
                    merged_env.insert(ek, ev);
                }
            }
            if let Some(item_env) = item_obj.get("environment").and_then(as_js_record) {
                for (ek, ev) in sort_js_object_keys(item_env.clone()) {
                    merged_env.insert(ek, ev);
                }
            }
            let merged_env = sort_js_object_keys(merged_env);

            let mut next = Map::new();
            if let Some(prev) = prev_obj {
                for (k, v) in sort_js_object_keys(prev) {
                    next.insert(k, v);
                }
            }
            for (k, v) in sort_js_object_keys(item_obj.clone()) {
                next.insert(k, v);
            }
            next.insert("environment".to_string(), Value::Object(merged_env));
            let next = sort_js_object_keys(next);
            base.insert(name, Value::Object(next));
        }
        result = ResolvedLayers::Map(sort_js_object_keys(base));
    }
    Ok(result)
}

/// Checks whether `input[field]` is a JSON object containing own property `key`.
pub fn has_record_key(input: &Value, field: &str, key: &str) -> bool {
    has_record_key_ref(input, field, key)
}

/// Checks whether a `package.json` document lists `dependency` in `dependencies` or `devDependencies`.
pub fn has_dependency(input: &Value, dependency: &str) -> bool {
    has_dependency_ref(input, dependency)
}

/// Extracts the file extension matching Node's `path.extname` rules (case-sensitive,
/// leading dotfiles return `""`, only the final dot segment is returned).
pub fn path_extension(filepath: &str) -> &str {
    path_extension_str(filepath)
}

/// Returns the static catalog of all 26 built-in formatters in exact priority order.
pub fn builtin_catalog() -> Vec<BuiltinDescriptor> {
    CATALOG
        .iter()
        .map(|spec| BuiltinDescriptor {
            name: spec.name.to_string(),
            extensions: spec.extensions.iter().map(|e| (*e).to_string()).collect(),
            environment: if spec.env.is_empty() {
                None
            } else {
                Some(
                    spec.env
                        .iter()
                        .map(|&(k, v)| (k.to_string(), v.to_string()))
                        .collect(),
                )
            },
        })
        .collect()
}

/// Returns the JSON representation of the 26-entry built-in formatter catalog.
pub fn builtin_catalog_json() -> Vec<Value> {
    let mut out = Vec::with_capacity(CATALOG.len());
    for spec in CATALOG {
        let mut entry = Map::new();
        entry.insert("name".to_string(), Value::String(spec.name.to_string()));
        entry.insert(
            "extensions".to_string(),
            Value::Array(
                spec.extensions
                    .iter()
                    .map(|e| Value::String((*e).to_string()))
                    .collect(),
            ),
        );
        if !spec.env.is_empty() {
            let mut env_map = Map::new();
            for &(k, v) in spec.env {
                env_map.insert(k.to_string(), Value::String(v.to_string()));
            }
            entry.insert("environment".to_string(), Value::Object(env_map));
        }
        out.push(Value::Object(entry));
    }
    out
}

/// Lists built-in formatter names matching an exact extension (e.g. `".ts"`, `".py"`, `".rs"`).
pub fn formatters_for_extension(extension: &str) -> Vec<&'static str> {
    CATALOG
        .iter()
        .filter(|spec| spec.extensions.contains(&extension))
        .map(|spec| spec.name)
        .collect()
}

/// Evaluates whether built-in formatter `name` is enabled under `env` and returns its
/// unexpanded command template (or `Value::Bool(false)` if disabled).
pub fn evaluate_builtin_command(name: &str, env: &Value) -> Result<Value, String> {
    match eval_builtin_ref(name, env)? {
        Some(cmd) => Ok(Value::Array(cmd.into_iter().map(Value::String).collect())),
        None => Ok(Value::Bool(false)),
    }
}

/// Typed wrapper over `evaluate_builtin_command` accepting a strongly-typed `ProbeEnv`.
pub fn evaluate_builtin_command_typed(
    name: &str,
    env: &ProbeEnv,
) -> Result<Option<Vec<String>>, String> {
    let value = serde_json::to_value(env).map_err(|e| e.to_string())?;
    eval_builtin_ref(name, &value)
}

/// Merges formatter config layers from lowest to highest precedence (matching
/// `packages/core/src/config/plugin/formatter.ts`).
pub fn resolve_config_layers(layers: &Value) -> Result<Value, String> {
    match resolve_layers_inner(layers)? {
        ResolvedLayers::None => Ok(Value::Null),
        ResolvedLayers::Bool(b) => Ok(Value::Bool(b)),
        ResolvedLayers::Map(m) => Ok(Value::Object(m)),
    }
}

/// Replaces the first `$FILE` placeholder in each command argument with `filepath`.
pub fn substitute_file_placeholder(command: &[String], filepath: &str) -> Vec<String> {
    command
        .iter()
        .map(|arg| substitute_one(arg, filepath))
        .collect()
}

/// Resolves all matching enabled formatters for `filepath` under `env` and config `layers`,
/// in priority order with `$FILE` substituted.
pub fn match_formatters_json(
    filepath: &str,
    env: &Value,
    layers: &Value,
) -> Result<Vec<Value>, String> {
    let resolved = resolve_layers_inner(layers)?;
    if matches!(resolved, ResolvedLayers::Bool(false)) {
        return Ok(Vec::new());
    }

    enum CmdOverride {
        UseBuiltin,
        Disabled,
        Custom(Vec<Value>),
    }

    struct ActiveEntry {
        name: String,
        extensions: Vec<Value>,
        environment: Option<Map<String, Value>>,
        command_override: CmdOverride,
    }

    let mut entries: Vec<ActiveEntry> = CATALOG
        .iter()
        .map(|spec| {
            let env_map = if spec.env.is_empty() {
                None
            } else {
                let mut m = Map::new();
                for &(k, v) in spec.env {
                    m.insert(k.to_string(), Value::String(v.to_string()));
                }
                Some(m)
            };
            ActiveEntry {
                name: spec.name.to_string(),
                extensions: spec
                    .extensions
                    .iter()
                    .map(|e| Value::String((*e).to_string()))
                    .collect(),
                environment: env_map,
                command_override: CmdOverride::UseBuiltin,
            }
        })
        .collect();

    if let ResolvedLayers::Map(resolved_map) = resolved {
        for (name, cfg_val) in resolved_map {
            let Some(cfg) = as_js_record(&cfg_val) else {
                continue;
            };
            if js_truthy(cfg.get("disabled")) {
                if let Some(pos) = entries.iter().position(|e| e.name == name) {
                    entries.remove(pos);
                }
                continue;
            }
            let built_in = CATALOG.iter().find(|s| s.name == name);
            let extensions: Vec<Value> = match cfg.get("extensions") {
                Some(Value::Array(arr)) => arr.clone(),
                _ => built_in
                    .map(|b| {
                        b.extensions
                            .iter()
                            .map(|e| Value::String((*e).to_string()))
                            .collect()
                    })
                    .unwrap_or_default(),
            };
            let mut merged_env = Map::new();
            if let Some(b) = built_in {
                for &(k, v) in b.env {
                    merged_env.insert(k.to_string(), Value::String(v.to_string()));
                }
            }
            if let Some(cfg_env) = cfg.get("environment").and_then(as_js_record) {
                for (ek, ev) in sort_js_object_keys(cfg_env.clone()) {
                    merged_env.insert(ek, ev);
                }
            }
            let merged_env = sort_js_object_keys(merged_env);
            let environment = (!merged_env.is_empty()).then_some(merged_env);

            let command_override = match (built_in, cfg.get("command")) {
                (_, Some(Value::Array(cmd))) => CmdOverride::Custom(cmd.clone()),
                (Some(_), _) => CmdOverride::UseBuiltin,
                (None, _) => CmdOverride::Disabled,
            };

            let next = ActiveEntry {
                name: name.clone(),
                extensions,
                environment,
                command_override,
            };
            if let Some(pos) = entries.iter().position(|e| e.name == name) {
                entries[pos] = next;
            } else {
                entries.push(next);
            }
        }
    }

    let ext = Value::String(path_extension_str(filepath).to_string());
    let mut matched = Vec::new();
    for entry in entries {
        if !entry.extensions.contains(&ext) {
            continue;
        }
        let expanded: Vec<String> = match entry.command_override {
            CmdOverride::Disabled => continue,
            CmdOverride::UseBuiltin => {
                let Some(cmd) = eval_builtin_ref(&entry.name, env)? else {
                    continue;
                };
                cmd.iter().map(|arg| substitute_one(arg, filepath)).collect()
            }
            CmdOverride::Custom(cmd_vals) => {
                let mut out = Vec::with_capacity(cmd_vals.len());
                for v in cmd_vals {
                    let Some(s) = v.as_str() else {
                        return Err("TypeError: arg.indexOf is not a function".to_string());
                    };
                    out.push(substitute_one(s, filepath));
                }
                out
            }
        };
        let mut item = Map::new();
        item.insert("name".to_string(), Value::String(entry.name));
        item.insert(
            "command".to_string(),
            Value::Array(expanded.into_iter().map(Value::String).collect()),
        );
        if let Some(env_map) = entry.environment {
            item.insert("environment".to_string(), Value::Object(env_map));
        }
        matched.push(Value::Object(item));
    }

    Ok(matched)
}

/// Strongly-typed convenience entrypoint for `match_formatters_json`.
pub fn match_formatters(
    filepath: &str,
    env: &ProbeEnv,
    layers: &[FormatterConfigLayer],
) -> Result<Vec<MatchedFormatter>, String> {
    let env_val = serde_json::to_value(env).map_err(|e| e.to_string())?;
    let layers_val = serde_json::to_value(layers).map_err(|e| e.to_string())?;
    let raw = match_formatters_json(filepath, &env_val, &layers_val)?;
    raw.into_iter()
        .map(|item| serde_json::from_value(item).map_err(|e| e.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn catalog_contains_all_26_builtin_formatters_in_order() {
        let catalog = builtin_catalog();
        assert_eq!(catalog.len(), 26);
        let names: Vec<&str> = catalog.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "gofmt",
                "mix",
                "oxfmt",
                "prettier",
                "biome",
                "zig",
                "clang-format",
                "ktlint",
                "ruff",
                "air",
                "uv",
                "rubocop",
                "standardrb",
                "htmlbeautifier",
                "dart",
                "ocamlformat",
                "terraform",
                "latexindent",
                "gleam",
                "shfmt",
                "nixfmt",
                "rustfmt",
                "pint",
                "ormolu",
                "cljfmt",
                "dfmt",
            ]
        );
        assert_eq!(
            formatters_for_extension(".ts"),
            vec!["oxfmt", "prettier", "biome"]
        );
        assert_eq!(formatters_for_extension(".py"), vec!["ruff", "uv"]);
        assert_eq!(
            formatters_for_extension(".rb"),
            vec!["rubocop", "standardrb"]
        );
        assert_eq!(formatters_for_extension(".rs"), vec!["rustfmt"]);
    }

    #[test]
    fn path_extension_matches_upstream_node_extname_matrix() {
        let cases = [
            ("test.match", ".match"),
            ("test.other", ".other"),
            ("test.MATCH", ".MATCH"),
            (".match", ""),
            ("README", ""),
            ("test.part.match", ".match"),
            ("/a/b.c/d", ""),
            ("C:\\repo\\src\\main.rs", ".rs"),
            ("/a/b/file.ts///", ".ts"),
            (".", ""),
            ("..", ""),
            ("file..ts", ".ts"),
        ];
        for (path, expected) in cases {
            assert_eq!(path_extension(path), expected, "path={path}");
        }
    }

    #[test]
    fn evaluates_config_and_probe_gated_builtins() {
        let env = json!({
            "executables": {
                "clang-format": "/usr/bin/clang-format",
                "ruff": "/usr/bin/ruff",
                "air": "/usr/bin/air",
                "uv": "/usr/bin/uv",
                "ocamlformat": "/usr/bin/ocamlformat",
                "rustfmt": "/usr/bin/rustfmt"
            },
            "npmBins": {
                "prettier": "/repo/node_modules/.bin/prettier",
                "oxfmt": "/repo/node_modules/.bin/oxfmt",
                "@biomejs/biome": "/repo/node_modules/.bin/biome"
            },
            "foundUp": {
                "package.json": ["/repo/package.json"],
                "biome.jsonc": ["/repo/biome.jsonc"],
                ".clang-format": ["/repo/.clang-format"],
                "pyproject.toml": ["/repo/pyproject.toml"],
                ".ocamlformat": ["/repo/.ocamlformat"],
                "composer.json": ["/repo/composer.json"]
            },
            "jsonFiles": {
                "/repo/package.json": {
                    "devDependencies": { "prettier": "^3.0.0", "oxfmt": "^0.1.0" }
                },
                "/repo/composer.json": {
                    "require-dev": { "laravel/pint": "^1.15" }
                }
            },
            "textFiles": {
                "/repo/pyproject.toml": "[tool.ruff]\nline-length = 100\n"
            },
            "commandProbes": {
                "air --help": { "exitCode": 0, "stdout": "An R language formatter\n" },
                "uv format --help": { "exitCode": 0, "stdout": "Format Python" }
            }
        });

        assert_eq!(
            evaluate_builtin_command("prettier", &env),
            Ok(json!(["/repo/node_modules/.bin/prettier", "--write", "$FILE"]))
        );
        assert_eq!(
            evaluate_builtin_command("oxfmt", &env),
            Ok(json!(["/repo/node_modules/.bin/oxfmt", "$FILE"]))
        );
        assert_eq!(
            evaluate_builtin_command("biome", &env),
            Ok(json!([
                "/repo/node_modules/.bin/biome",
                "format",
                "--write",
                "$FILE"
            ]))
        );
        assert_eq!(
            evaluate_builtin_command("clang-format", &env),
            Ok(json!(["/usr/bin/clang-format", "-i", "$FILE"]))
        );
        assert_eq!(
            evaluate_builtin_command("ruff", &env),
            Ok(json!(["/usr/bin/ruff", "format", "$FILE"]))
        );
        assert_eq!(
            evaluate_builtin_command("air", &env),
            Ok(json!(["/usr/bin/air", "format", "$FILE"]))
        );
        assert_eq!(
            evaluate_builtin_command("uv", &env),
            Ok(json!(["/usr/bin/uv", "format", "--", "$FILE"]))
        );
        assert_eq!(
            evaluate_builtin_command("ocamlformat", &env),
            Ok(json!(["/usr/bin/ocamlformat", "-i", "$FILE"]))
        );
        assert_eq!(
            evaluate_builtin_command("pint", &env),
            Ok(json!(["./vendor/bin/pint", "$FILE"]))
        );

        let wrong_air = json!({
            "executables": { "air": "/usr/bin/air" },
            "commandProbes": { "air --help": { "exitCode": 0, "stdout": "Air live reload for Go" } }
        });
        assert_eq!(evaluate_builtin_command("air", &wrong_air), Ok(json!(false)));
    }

    #[test]
    fn resolves_layered_configs_and_matches_formatters_in_priority_order() {
        let mut env = ProbeEnv::default();
        env.executables
            .insert("rustfmt".into(), "/usr/bin/rustfmt".into());
        env.executables.insert("ruff".into(), "/usr/bin/ruff".into());
        env.found_up
            .insert("ruff.toml".into(), vec!["/repo/ruff.toml".into()]);

        let Ok(disabled) = match_formatters(
            "/repo/src/lib.rs",
            &env,
            &[FormatterConfigLayer::Toggle(false)],
        ) else {
            panic!("expected disabled result");
        };
        assert!(disabled.is_empty());

        let mut layer1 = BTreeMap::new();
        layer1.insert(
            "rustfmt".into(),
            FormatterConfigEntry {
                disabled: Some(true),
                environment: Some(BTreeMap::from([("A".into(), "1".into())])),
                ..FormatterConfigEntry::default()
            },
        );
        let mut layer2 = BTreeMap::new();
        layer2.insert(
            "rustfmt".into(),
            FormatterConfigEntry {
                disabled: Some(false),
                environment: Some(BTreeMap::from([("B".into(), "2".into())])),
                ..FormatterConfigEntry::default()
            },
        );
        let Ok(matched) = match_formatters(
            "/repo/src/lib.rs",
            &env,
            &[
                FormatterConfigLayer::Entries(layer1),
                FormatterConfigLayer::Entries(layer2),
            ],
        ) else {
            panic!("expected re-enabled rustfmt");
        };
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].name, "rustfmt");
        assert_eq!(matched[0].command, vec!["/usr/bin/rustfmt", "/repo/src/lib.rs"]);
        assert_eq!(
            matched[0].environment,
            Some(BTreeMap::from([
                ("A".into(), "1".into()),
                ("B".into(), "2".into()),
            ]))
        );
    }
}
