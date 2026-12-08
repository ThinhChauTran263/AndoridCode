//! The Rust port of `packages/util/code-language/src/index.ts`.

#![forbid(unsafe_code)]

/// Every recognized filename suffix, one entry each, matching `CODE_HIGHLIGHT_EXTENSIONS`.
pub const CODE_HIGHLIGHT_EXTENSIONS: &[&str] = &[
    "ts",
    "tsx",
    "mts",
    "cts",
    "js",
    "jsx",
    "mjs",
    "cjs",
    "sh",
    "bash",
    "zsh",
    "fish",
    "json",
    "jsonc",
    "jsonl",
    "ndjson",
    "ipynb",
    "csv",
    "py",
    "pyw",
    "pyi",
    "rb",
    "rake",
    "gemspec",
    "go",
    "rs",
    "java",
    "c",
    "h",
    "cc",
    "cpp",
    "cxx",
    "hh",
    "hpp",
    "hxx",
    "cs",
    "kt",
    "kts",
    "swift",
    "php",
    "yaml",
    "yml",
    "toml",
    "ini",
    "conf",
    "cfg",
    "properties",
    "env",
    "log",
    "diff",
    "patch",
    "http",
    "md",
    "markdown",
    "mdx",
    "rst",
    "tex",
    "sty",
    "cls",
    "bib",
    "adoc",
    "html",
    "htm",
    "xhtml",
    "css",
    "scss",
    "less",
    "sql",
    "xml",
    "xsd",
    "xsl",
    "xslt",
    "plist",
    "svg",
    "lua",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "psd1",
    "r",
    "jl",
    "dart",
    "scala",
    "clj",
    "cljs",
    "edn",
    "erl",
    "hrl",
    "ex",
    "exs",
    "hs",
    "fs",
    "fsi",
    "fsx",
    "vb",
    "pl",
    "pm",
    "v",
    "sv",
    "svh",
    "graphql",
    "gql",
    "proto",
    "tf",
    "tfvars",
    "hcl",
    "nix",
    "vue",
    "svelte",
    "makefile",
    "mk",
    "cmake",
    "gradle",
    "groovy",
];

fn extension_for_path(path: &str) -> Option<String> {
    let base = match path.rfind(['/', '\\']) {
        Some(idx) => &path[idx + 1..],
        None => path,
    };
    let dot = base.rfind('.')?;
    Some(base[dot + 1..].to_lowercase())
}

fn canonical_language(extension: &str) -> Option<&'static str> {
    match extension {
        "ts" | "tsx" | "mts" | "cts" => Some("typescript"),
        "js" | "jsx" | "mjs" | "cjs" => Some("javascript"),
        "sh" | "bash" | "zsh" => Some("shellscript"),
        "fish" => Some("fish"),
        "json" | "jsonc" | "jsonl" | "ndjson" | "ipynb" => Some("json"),
        "csv" => Some("csv"),
        "py" | "pyw" | "pyi" => Some("python"),
        "rb" | "rake" | "gemspec" => Some("ruby"),
        "go" => Some("go"),
        "rs" => Some("rust"),
        "java" => Some("java"),
        "c" | "h" => Some("c"),
        "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" => Some("cpp"),
        "cs" => Some("csharp"),
        "kt" | "kts" => Some("kotlin"),
        "swift" => Some("swift"),
        "php" => Some("php"),
        "yaml" | "yml" => Some("yaml"),
        "toml" => Some("toml"),
        "ini" | "conf" | "cfg" | "properties" => Some("ini"),
        "env" => Some("dotenv"),
        "log" => Some("log"),
        "diff" | "patch" => Some("diff"),
        "http" => Some("http"),
        "md" | "markdown" => Some("markdown"),
        "mdx" => Some("mdx"),
        "rst" => Some("rst"),
        "tex" | "sty" | "cls" => Some("latex"),
        "bib" => Some("bibtex"),
        "adoc" => Some("asciidoc"),
        "html" | "htm" | "xhtml" => Some("html"),
        "css" => Some("css"),
        "scss" => Some("scss"),
        "less" => Some("less"),
        "sql" => Some("sql"),
        "xml" | "xsd" | "xsl" | "xslt" | "plist" | "svg" => Some("xml"),
        "lua" => Some("lua"),
        "bat" | "cmd" => Some("bat"),
        "ps1" | "psm1" | "psd1" => Some("powershell"),
        "r" => Some("r"),
        "jl" => Some("julia"),
        "dart" => Some("dart"),
        "scala" => Some("scala"),
        "clj" | "cljs" | "edn" => Some("clojure"),
        "erl" | "hrl" => Some("erlang"),
        "ex" | "exs" => Some("elixir"),
        "hs" => Some("haskell"),
        "fs" | "fsi" | "fsx" => Some("fsharp"),
        "vb" => Some("vb"),
        "pl" | "pm" => Some("perl"),
        "v" => Some("verilog"),
        "sv" | "svh" => Some("system-verilog"),
        "graphql" | "gql" => Some("graphql"),
        "proto" => Some("proto"),
        "tf" | "tfvars" | "hcl" => Some("hcl"),
        "nix" => Some("nix"),
        "vue" => Some("vue"),
        "svelte" => Some("svelte"),
        "makefile" | "mk" => Some("make"),
        "cmake" => Some("cmake"),
        "gradle" | "groovy" => Some("groovy"),
        _ => None,
    }
}

fn read_lang_override(extension: &str) -> Option<&'static str> {
    match extension {
        "tsx" => Some("tsx"),
        "jsx" => Some("jsx"),
        "tf" => Some("tf"),
        "tfvars" => Some("tfvars"),
        "gradle" => Some("gradle"),
        _ => None,
    }
}

fn short_by_language(canonical: &str) -> Option<&'static str> {
    match canonical {
        "typescript" => Some("ts"),
        "javascript" => Some("js"),
        "shellscript" => Some("sh"),
        "fish" => Some("fish"),
        "json" => Some("json"),
        "csv" => Some("csv"),
        "python" => Some("py"),
        "ruby" => Some("rb"),
        "go" => Some("go"),
        "rust" => Some("rs"),
        "java" => Some("java"),
        "c" => Some("c"),
        "cpp" => Some("cpp"),
        "csharp" => Some("cs"),
        "kotlin" => Some("kotlin"),
        "swift" => Some("swift"),
        "php" => Some("php"),
        "yaml" => Some("yaml"),
        "toml" => Some("toml"),
        "ini" => Some("ini"),
        "dotenv" => Some("env"),
        "log" => Some("log"),
        "diff" => Some("diff"),
        "http" => Some("http"),
        "markdown" => Some("md"),
        "mdx" => Some("mdx"),
        "rst" => Some("rst"),
        "latex" => Some("tex"),
        "bibtex" => Some("bib"),
        "asciidoc" => Some("adoc"),
        "html" => Some("html"),
        "css" => Some("css"),
        "scss" => Some("scss"),
        "less" => Some("less"),
        "sql" => Some("sql"),
        "xml" => Some("xml"),
        "lua" => Some("lua"),
        "bat" => Some("bat"),
        "powershell" => Some("ps1"),
        "r" => Some("r"),
        "julia" => Some("jl"),
        "dart" => Some("dart"),
        "scala" => Some("scala"),
        "clojure" => Some("clj"),
        "erlang" => Some("erl"),
        "elixir" => Some("ex"),
        "haskell" => Some("hs"),
        "fsharp" => Some("fs"),
        "vb" => Some("vb"),
        "perl" => Some("pl"),
        "verilog" => Some("v"),
        "system-verilog" => Some("sv"),
        "graphql" => Some("graphql"),
        "proto" => Some("proto"),
        "hcl" => Some("hcl"),
        "nix" => Some("nix"),
        "vue" => Some("vue"),
        "svelte" => Some("svelte"),
        "make" => Some("make"),
        "cmake" => Some("cmake"),
        "groovy" => Some("groovy"),
        _ => None,
    }
}

/// Port of `languageForPath` (`packages/util/code-language/src/index.ts:212`).
pub fn language_for_path(path: String) -> Result<Option<String>, String> {
    let Some(ext) = extension_for_path(&path) else {
        return Ok(None);
    };
    Ok(canonical_language(&ext).map(str::to_owned))
}

/// Port of `readLangHintForPath` (`packages/util/code-language/src/index.ts:228`).
pub fn read_lang_hint_for_path(path: String) -> Result<Option<String>, String> {
    let Some(ext) = extension_for_path(&path) else {
        return Ok(None);
    };
    let Some(canonical) = canonical_language(&ext) else {
        return Ok(None);
    };
    let hint = read_lang_override(&ext).or_else(|| short_by_language(canonical));
    Ok(hint.map(str::to_owned))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn lang(p: &str) -> Option<String> {
        language_for_path(p.to_string()).unwrap()
    }

    fn hint(p: &str) -> Option<String> {
        read_lang_hint_for_path(p.to_string()).unwrap()
    }

    #[test]
    fn resolves_core_and_special_filenames() {
        assert_eq!(lang("src/a.ts").as_deref(), Some("typescript"));
        assert_eq!(lang("src/a.TSX").as_deref(), Some("typescript"));
        assert_eq!(lang("C:\\path\\X.PS1").as_deref(), Some("powershell"));
        assert_eq!(lang("C:\\Proj\\Build.CMD").as_deref(), Some("bat"));
        assert_eq!(lang("Cargo.toml").as_deref(), Some("toml"));
        assert_eq!(lang("CMakeLists.cmake").as_deref(), Some("cmake"));
        assert_eq!(lang("foo.makefile").as_deref(), Some("make"));
        assert_eq!(lang(".env").as_deref(), Some("dotenv"));
        assert_eq!(lang("Dockerfile"), None);
        assert_eq!(lang("Makefile"), None);
        assert_eq!(lang("CMakeLists.txt"), None);
        assert_eq!(lang(".gitignore"), None);
        assert_eq!(lang("trailingdot."), None);
        assert_eq!(lang("foo.constructor"), None);
        assert_eq!(lang("foo.__proto__"), None);
        assert_eq!(lang("/dir.py/plain"), None);
        assert_eq!(lang("a.py.bak"), None);
        assert_eq!(lang("table.tsv"), None);
    }

    #[test]
    fn resolves_read_lang_hints_and_overrides() {
        assert_eq!(hint("src/a.ts").as_deref(), Some("ts"));
        assert_eq!(hint("src/a.tsx").as_deref(), Some("tsx"));
        assert_eq!(hint("src/a.js").as_deref(), Some("js"));
        assert_eq!(hint("src/a.jsx").as_deref(), Some("jsx"));
        assert_eq!(hint("nomad.hcl").as_deref(), Some("hcl"));
        assert_eq!(hint("main.tf").as_deref(), Some("tf"));
        assert_eq!(hint("terraform.tfvars").as_deref(), Some("tfvars"));
        assert_eq!(hint("build.gradle").as_deref(), Some("gradle"));
        assert_eq!(hint("build.groovy").as_deref(), Some("groovy"));
        assert_eq!(hint("build.ps1").as_deref(), Some("ps1"));
        assert_eq!(hint("top.svh").as_deref(), Some("sv"));
        assert_eq!(hint(".env").as_deref(), Some("env"));
        assert_eq!(hint("Makefile"), None);
    }

    #[test]
    fn code_highlight_extensions_are_unique_and_resolve() {
        let unique: HashSet<&str> = CODE_HIGHLIGHT_EXTENSIONS.iter().copied().collect();
        assert_eq!(unique.len(), CODE_HIGHLIGHT_EXTENSIONS.len());
        assert!(CODE_HIGHLIGHT_EXTENSIONS.len() > 100);
        for ext in CODE_HIGHLIGHT_EXTENSIONS {
            let p = format!("file.{ext}");
            assert!(lang(&p).is_some(), "missing lang for {ext}");
            assert!(hint(&p).is_some(), "missing hint for {ext}");
        }
    }
}
