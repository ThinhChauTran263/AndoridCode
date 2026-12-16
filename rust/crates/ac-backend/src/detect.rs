//! Project type detection (`ProjectDetector`) and preferred tier mapping (Design Doc §0.4).
//!
//! Reads up to 50 indicator files strictly through [`WorkspaceFs`] (Invariant I-5), classifies
//! root and monorepo subdirectories into [`ProjectKind`], and caches results in
//! `.androidcode/detect.json` invalidated automatically by SHA-256 of the indicator set.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{BackendKind, DistributionFlavor, FsError, WorkspaceFs, WsPath};

const MAX_INDICATOR_FILES: usize = 50;
const DETECT_CACHE_PATH: &str = ".androidcode/detect.json";

/// High-level project classification matching Design Doc Table 0.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    WebSpa,
    WebSsr,
    NodeServer,
    PythonServer,
    PythonScript,
    Go,
    Rust,
    Php,
    Jvm,
    MobileBuild,
    Container,
    StaticSite,
    Unknown,
}

/// Classification result for a single directory (workspace root or monorepo subproject).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubprojectDetection {
    pub path: WsPath,
    pub kind: ProjectKind,
    pub framework_hint: Option<String>,
    pub has_container_config: bool,
}

/// Complete detection report for a workspace, serializable to `.androidcode/detect.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectionReport {
    pub version: u32,
    pub indicator_hash: String,
    pub projects: Vec<SubprojectDetection>,
    #[serde(skip)]
    pub from_cache: bool,
}

impl DetectionReport {
    /// Returns the most specific [`ProjectKind`] matching `cwd` (deepest matching subproject
    /// prefix for monorepos, falling back to workspace root or `ProjectKind::Unknown`).
    pub fn kind_for_cwd(&self, cwd: &WsPath) -> ProjectKind {
        self.project_for_cwd(cwd)
            .map(|p| p.kind)
            .unwrap_or(ProjectKind::Unknown)
    }

    pub fn project_for_cwd(&self, cwd: &WsPath) -> Option<&SubprojectDetection> {
        let target = cwd.as_str();
        let mut best: Option<&SubprojectDetection> = None;
        let mut best_len: isize = -1;

        for proj in &self.projects {
            let prefix = proj.path.as_str();
            let matches = if prefix.is_empty() {
                true
            } else {
                target == prefix
                    || target
                        .strip_prefix(prefix)
                        .map(|rest| rest.starts_with('/'))
                        .unwrap_or(false)
            };
            if matches {
                let len = prefix.len() as isize;
                if len > best_len {
                    best_len = len;
                    best = Some(proj);
                }
            }
        }
        best
    }
}

/// Indicator-driven workspace classifier with `.androidcode/detect.json` caching.
#[derive(Debug, Default, Clone)]
pub struct ProjectDetector;

impl ProjectDetector {
    pub fn new() -> Self {
        Self
    }

    /// Returns the ordered list of candidate backends for `(kind, flavor)` per Design Doc Table 0.4.
    pub fn preferred_tiers(kind: ProjectKind, flavor: DistributionFlavor) -> Vec<BackendKind> {
        match (kind, flavor) {
            (ProjectKind::WebSpa, DistributionFlavor::Sideload) => vec![
                BackendKind::Instant,
                BackendKind::LocalPack,
                BackendKind::ProotLinux,
                BackendKind::AvfLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
            ],
            (ProjectKind::WebSpa, DistributionFlavor::Play) => vec![
                BackendKind::Instant,
                BackendKind::AvfLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
            ],

            (
                ProjectKind::WebSsr | ProjectKind::NodeServer | ProjectKind::PythonServer,
                DistributionFlavor::Sideload,
            ) => vec![
                BackendKind::LocalPack,
                BackendKind::AvfLinux,
                BackendKind::ProotLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
            ],
            (
                ProjectKind::WebSsr | ProjectKind::NodeServer | ProjectKind::PythonServer,
                DistributionFlavor::Play,
            ) => vec![
                BackendKind::AvfLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
            ],

            (ProjectKind::PythonScript, DistributionFlavor::Sideload) => vec![
                BackendKind::LocalPack,
                BackendKind::Instant,
                BackendKind::AvfLinux,
                BackendKind::ProotLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
            ],
            (ProjectKind::PythonScript, DistributionFlavor::Play) => vec![
                BackendKind::Instant,
                BackendKind::AvfLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
            ],

            (
                ProjectKind::Go | ProjectKind::Rust | ProjectKind::Jvm,
                DistributionFlavor::Sideload,
            ) => vec![
                BackendKind::AvfLinux,
                BackendKind::ProotLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
            ],
            (ProjectKind::Go | ProjectKind::Rust | ProjectKind::Jvm, DistributionFlavor::Play) => {
                vec![
                    BackendKind::AvfLinux,
                    BackendKind::RemoteSsh,
                    BackendKind::CloudSandbox,
                ]
            }

            (ProjectKind::Php, DistributionFlavor::Sideload) => vec![
                BackendKind::AvfLinux,
                BackendKind::ProotLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
                BackendKind::Instant,
            ],
            (ProjectKind::Php, DistributionFlavor::Play) => vec![
                BackendKind::Instant,
                BackendKind::AvfLinux,
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
            ],

            (ProjectKind::MobileBuild, _) => {
                vec![BackendKind::RemoteSsh, BackendKind::CloudSandbox]
            }

            (ProjectKind::Container, _) => vec![
                BackendKind::RemoteSsh,
                BackendKind::CloudSandbox,
                BackendKind::AvfLinux,
            ],

            (ProjectKind::StaticSite, _) => vec![BackendKind::Instant],

            (ProjectKind::Unknown, _) => Vec::new(),
        }
    }

    /// Inspects indicator files through `fs`, checks `.androidcode/detect.json`, and returns a
    /// freshly computed or cache-validated [`DetectionReport`].
    pub async fn detect(&self, fs: &dyn WorkspaceFs) -> Result<DetectionReport, FsError> {
        let entries = fs.list(&WsPath::root(), 3).await?;

        let mut indicator_paths: Vec<WsPath> = Vec::new();
        let mut dir_files: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut dir_subdirs: BTreeMap<String, Vec<String>> = BTreeMap::new();

        for entry in &entries {
            let rel = entry.path.as_str();
            if rel.starts_with(".androidcode/") || rel == ".androidcode" {
                continue;
            }
            let (parent, name) = split_parent_name(rel);
            if entry.is_dir {
                dir_subdirs
                    .entry(parent.to_string())
                    .or_default()
                    .push(name.to_string());
                continue;
            }
            dir_files
                .entry(parent.to_string())
                .or_default()
                .push(name.to_string());

            if is_indicator_filename(name) && indicator_paths.len() < MAX_INDICATOR_FILES {
                indicator_paths.push(entry.path.clone());
            }
        }

        indicator_paths.sort();

        // Read indicator contents and compute deterministic fingerprint hash
        let mut hasher = Sha256::new();
        for (dir, files) in &dir_files {
            hasher.update(b"DIR:");
            hasher.update(dir.as_bytes());
            for f in files {
                if is_relevant_presence_filename(f) {
                    hasher.update(b"|");
                    hasher.update(f.as_bytes());
                }
            }
            hasher.update(b"\n");
        }
        for (dir, subdirs) in &dir_subdirs {
            for sd in subdirs {
                if sd.ends_with(".xcodeproj") {
                    hasher.update(b"XCODE:");
                    hasher.update(dir.as_bytes());
                    hasher.update(b"/");
                    hasher.update(sd.as_bytes());
                    hasher.update(b"\n");
                }
            }
        }

        let mut indicator_contents: BTreeMap<String, String> = BTreeMap::new();
        for p in &indicator_paths {
            if let Ok(bytes) = fs.read(p).await {
                let capped = &bytes[..bytes.len().min(64 * 1024)];
                hasher.update(b"FILE:");
                hasher.update(p.as_str().as_bytes());
                hasher.update(b"\0");
                hasher.update(capped);
                hasher.update(b"\n");
                indicator_contents.insert(
                    p.as_str().to_string(),
                    String::from_utf8_lossy(capped).into_owned(),
                );
            }
        }

        let indicator_hash = hex::encode(hasher.finalize());

        // Check cached .androidcode/detect.json
        if let Ok(cache_path) = WsPath::parse(DETECT_CACHE_PATH) {
            if let Ok(raw) = fs.read(&cache_path).await {
                if let Ok(mut cached) = serde_json::from_slice::<DetectionReport>(&raw) {
                    if cached.version == 1 && cached.indicator_hash == indicator_hash {
                        cached.from_cache = true;
                        return Ok(cached);
                    }
                }
            }
        }

        // Collect candidate directories to classify (always include workspace root "")
        let mut candidate_dirs: BTreeSet<String> = BTreeSet::new();
        candidate_dirs.insert(String::new());
        for dir in dir_files.keys() {
            if !dir.is_empty() && dir.matches('/').count() <= 1 {
                candidate_dirs.insert(dir.clone());
            }
        }
        for dir in dir_subdirs.keys() {
            if !dir.is_empty() && dir.matches('/').count() <= 1 {
                candidate_dirs.insert(dir.clone());
            }
        }

        let mut projects = Vec::new();
        for dir in candidate_dirs {
            let files = dir_files.get(&dir).map(Vec::as_slice).unwrap_or(&[]);
            let subdirs = dir_subdirs.get(&dir).map(Vec::as_slice).unwrap_or(&[]);
            let detected = classify_directory(&dir, files, subdirs, &indicator_contents);
            if dir.is_empty() || detected.kind != ProjectKind::Unknown {
                if let Ok(ws_dir) = WsPath::parse(&dir) {
                    projects.push(SubprojectDetection {
                        path: ws_dir,
                        kind: detected.kind,
                        framework_hint: detected.framework_hint,
                        has_container_config: detected.has_container_config,
                    });
                }
            }
        }

        let report = DetectionReport {
            version: 1,
            indicator_hash,
            projects,
            from_cache: false,
        };

        // Best-effort cache persistence (never fails detection if FS is read-only)
        if let Ok(cache_path) = WsPath::parse(DETECT_CACHE_PATH) {
            if let Ok(serialized) = serde_json::to_vec_pretty(&report) {
                let _ = fs.write_atomic(&cache_path, &serialized).await;
            }
        }

        Ok(report)
    }
}

struct DirClassification {
    kind: ProjectKind,
    framework_hint: Option<String>,
    has_container_config: bool,
}

fn split_parent_name(rel: &str) -> (&str, &str) {
    match rel.rsplit_once('/') {
        Some((parent, name)) => (parent, name),
        None => ("", rel),
    }
}

fn join_dir_file(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn is_indicator_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "package.json"
            | "requirements.txt"
            | "pyproject.toml"
            | "go.mod"
            | "cargo.toml"
            | "composer.json"
            | "artisan"
            | "pom.xml"
            | "build.gradle"
            | "build.gradle.kts"
            | "pubspec.yaml"
            | "dockerfile"
            | "compose.yaml"
            | "compose.yml"
            | "docker-compose.yml"
            | "docker-compose.yaml"
    ) || lower.starts_with("vite.config.")
        || lower.starts_with("next.config.")
        || lower.starts_with("nuxt.config.")
        || lower.starts_with("astro.config.")
        || lower.starts_with("svelte.config.")
}

fn is_relevant_presence_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    is_indicator_filename(&lower)
        || lower.ends_with(".html")
        || lower.ends_with(".htm")
        || lower.ends_with(".css")
        || lower.ends_with(".js")
        || lower.ends_with(".py")
        || lower.ends_with(".ipynb")
}

fn parse_package_json_deps(raw: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return deps;
    };
    for field in ["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(obj) = val.get(field).and_then(|v| v.as_object()) {
            for k in obj.keys() {
                deps.insert(k.to_ascii_lowercase());
            }
        }
    }
    deps
}

fn classify_directory(
    dir: &str,
    files: &[String],
    subdirs: &[String],
    contents: &BTreeMap<String, String>,
) -> DirClassification {
    let lower_files: BTreeSet<String> = files.iter().map(|f| f.to_ascii_lowercase()).collect();
    let has_container_config = lower_files.contains("dockerfile")
        || lower_files.contains("compose.yaml")
        || lower_files.contains("compose.yml")
        || lower_files.contains("docker-compose.yml")
        || lower_files.contains("docker-compose.yaml");

    let read_file = |name: &str| -> Option<&str> {
        let key = join_dir_file(dir, name);
        contents.get(&key).map(String::as_str)
    };

    // 1. Mobile builds (Android Gradle plugin / Flutter / Xcode project)
    if subdirs
        .iter()
        .any(|sd| sd.to_ascii_lowercase().ends_with(".xcodeproj"))
    {
        return DirClassification {
            kind: ProjectKind::MobileBuild,
            framework_hint: Some("xcode".into()),
            has_container_config,
        };
    }
    if let Some(pubspec) = read_file("pubspec.yaml") {
        if pubspec.to_ascii_lowercase().contains("flutter") {
            return DirClassification {
                kind: ProjectKind::MobileBuild,
                framework_hint: Some("flutter".into()),
                has_container_config,
            };
        }
    }
    for gradle_name in ["build.gradle.kts", "build.gradle"] {
        if let Some(gradle_src) = read_file(gradle_name) {
            if gradle_src.contains("com.android.application")
                || gradle_src.contains("com.android.library")
            {
                return DirClassification {
                    kind: ProjectKind::MobileBuild,
                    framework_hint: Some("android".into()),
                    has_container_config,
                };
            }
        }
    }

    // 2. JavaScript / TypeScript projects (WebSsr vs WebSpa vs NodeServer)
    let has_index_html = lower_files.contains("index.html");
    let has_vite_config = lower_files.iter().any(|f| f.starts_with("vite.config."));
    let has_next_config = lower_files.iter().any(|f| f.starts_with("next.config."));
    let has_nuxt_config = lower_files.iter().any(|f| f.starts_with("nuxt.config."));
    let astro_server_output = lower_files
        .iter()
        .find(|f| f.starts_with("astro.config."))
        .and_then(|cfg_name| {
            contents
                .get(&join_dir_file(dir, cfg_name))
                .map(|raw| raw.contains("server") || raw.contains("hybrid"))
        })
        .unwrap_or(false);

    let pkg_deps = read_file("package.json")
        .map(parse_package_json_deps)
        .unwrap_or_default();

    let has_ssr_dep = has_next_config
        || has_nuxt_config
        || pkg_deps.contains("next")
        || pkg_deps.contains("nuxt")
        || pkg_deps.contains("@sveltejs/kit")
        || pkg_deps.iter().any(|d| d.starts_with("@remix-run/"))
        || (pkg_deps.contains("astro") && astro_server_output);

    if has_ssr_dep {
        let hint = if pkg_deps.contains("next") || has_next_config {
            "nextjs"
        } else if pkg_deps.contains("nuxt") || has_nuxt_config {
            "nuxt"
        } else if pkg_deps.contains("@sveltejs/kit") {
            "sveltekit"
        } else if pkg_deps.contains("astro") {
            "astro-ssr"
        } else {
            "remix"
        };
        return DirClassification {
            kind: ProjectKind::WebSsr,
            framework_hint: Some(hint.into()),
            has_container_config,
        };
    }

    let has_spa_dep = pkg_deps.contains("react")
        || pkg_deps.contains("vue")
        || pkg_deps.contains("svelte")
        || pkg_deps.contains("preact");

    if has_index_html && (has_vite_config || has_spa_dep) {
        let hint = if pkg_deps.contains("vue") {
            "vue"
        } else if pkg_deps.contains("svelte") {
            "svelte"
        } else if pkg_deps.contains("preact") {
            "preact"
        } else if pkg_deps.contains("react") {
            "react"
        } else {
            "vite"
        };
        return DirClassification {
            kind: ProjectKind::WebSpa,
            framework_hint: Some(hint.into()),
            has_container_config,
        };
    }

    let has_node_server_dep = pkg_deps.contains("express")
        || pkg_deps.contains("fastify")
        || pkg_deps.contains("hono")
        || pkg_deps.contains("koa")
        || pkg_deps.contains("@nestjs/core");
    if has_node_server_dep {
        let hint = ["express", "fastify", "hono", "koa", "@nestjs/core"]
            .into_iter()
            .find(|d| pkg_deps.contains(*d))
            .map(str::to_string);
        return DirClassification {
            kind: ProjectKind::NodeServer,
            framework_hint: hint,
            has_container_config,
        };
    }

    // 3. Python Server vs Python Script
    let py_manifest = read_file("requirements.txt")
        .or_else(|| read_file("pyproject.toml"))
        .map(str::to_ascii_lowercase);
    if let Some(ref py_text) = py_manifest {
        if py_text.contains("fastapi") || py_text.contains("django") || py_text.contains("flask") {
            let hint = if py_text.contains("fastapi") {
                "fastapi"
            } else if py_text.contains("django") {
                "django"
            } else {
                "flask"
            };
            return DirClassification {
                kind: ProjectKind::PythonServer,
                framework_hint: Some(hint.into()),
                has_container_config,
            };
        }
    }

    // 4. Go / Rust / PHP / JVM
    if lower_files.contains("go.mod") {
        return DirClassification {
            kind: ProjectKind::Go,
            framework_hint: Some("go".into()),
            has_container_config,
        };
    }
    if lower_files.contains("cargo.toml") {
        return DirClassification {
            kind: ProjectKind::Rust,
            framework_hint: Some("cargo".into()),
            has_container_config,
        };
    }
    if lower_files.contains("composer.json") || lower_files.contains("artisan") {
        let hint = if lower_files.contains("artisan") {
            "laravel"
        } else {
            "php"
        };
        return DirClassification {
            kind: ProjectKind::Php,
            framework_hint: Some(hint.into()),
            has_container_config,
        };
    }
    if lower_files.contains("pom.xml")
        || lower_files.contains("build.gradle")
        || lower_files.contains("build.gradle.kts")
    {
        return DirClassification {
            kind: ProjectKind::Jvm,
            framework_hint: Some(if lower_files.contains("pom.xml") {
                "maven".into()
            } else {
                "gradle".into()
            }),
            has_container_config,
        };
    }

    // 5. Python script (.py / .ipynb without web framework)
    if lower_files
        .iter()
        .any(|f| f.ends_with(".py") || f.ends_with(".ipynb"))
    {
        return DirClassification {
            kind: ProjectKind::PythonScript,
            framework_hint: Some("python".into()),
            has_container_config,
        };
    }

    // 6. Container-focused project
    if has_container_config {
        return DirClassification {
            kind: ProjectKind::Container,
            framework_hint: Some("docker".into()),
            has_container_config: true,
        };
    }

    // 7. Static HTML/CSS/JS site
    if lower_files
        .iter()
        .any(|f| f.ends_with(".html") || f.ends_with(".htm"))
    {
        return DirClassification {
            kind: ProjectKind::StaticSite,
            framework_hint: Some("static".into()),
            has_container_config,
        };
    }

    DirClassification {
        kind: ProjectKind::Unknown,
        framework_hint: None,
        has_container_config,
    }
}
