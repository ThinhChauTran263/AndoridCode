//! Pure-Rust port of ZCode shared skill-directory scan policy
//! (`packages/shared/src/skill-scan-policy.ts`).
//!
//! Ensures desktop/mobile/agent skill discovery applies one unified exclusion
//! and depth-bound policy: skips content-heavy build/dependency directories
//! (`node_modules`, `dist`, `target`, etc.) and hidden dot-directories except
//! `.system`, capped at `MAX_SKILL_SCAN_DEPTH = 8`.

#![forbid(unsafe_code)]

/// Canonical skill definition file name.
pub const SKILL_FILE_NAME: &str = "SKILL.md";

/// Maximum recursion depth relative to the scan root (root itself is 0).
pub const MAX_SKILL_SCAN_DEPTH: usize = 8;

/// Subdirectory names skipped unconditionally during recursive skill scans.
pub const SKILL_SCAN_EXCLUDED_DIRECTORY_NAMES: &[&str] = &[
    "node_modules",
    "dist",
    "build",
    "out",
    "target",
    "vendor",
    "coverage",
    ".cache",
    ".next",
    ".turbo",
    ".venv",
    "__pycache__",
];

/// Dot-directories explicitly allowed during skill discovery.
pub const SKILL_DISCOVERY_DOT_DIR_ALLOWLIST: &[&str] = &[".system"];

/// Returns `true` if recursive skill discovery should descend into `entry_name`.
pub fn should_walk_skill_directory_entry(entry_name: &str) -> bool {
    if SKILL_SCAN_EXCLUDED_DIRECTORY_NAMES.contains(&entry_name) {
        return false;
    }
    if !entry_name.starts_with('.') {
        return true;
    }
    SKILL_DISCOVERY_DOT_DIR_ALLOWLIST.contains(&entry_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_build_and_hidden_dirs_while_allowing_system_and_normal_dirs() {
        assert!(should_walk_skill_directory_entry("rust-patterns"));
        assert!(should_walk_skill_directory_entry(".system"));
        assert!(!should_walk_skill_directory_entry("node_modules"));
        assert!(!should_walk_skill_directory_entry("target"));
        assert!(!should_walk_skill_directory_entry("__pycache__"));
        assert!(!should_walk_skill_directory_entry(".git"));
        assert!(!should_walk_skill_directory_entry(".agents"));
        assert!(!should_walk_skill_directory_entry(".cursor"));
        assert_eq!(SKILL_FILE_NAME, "SKILL.md");
        assert_eq!(MAX_SKILL_SCAN_DEPTH, 8);
    }
}
