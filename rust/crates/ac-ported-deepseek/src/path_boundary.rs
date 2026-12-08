//! The Rust port of `packages/sandbox/sandbox-windows-acl/src/path-boundary.ts`.




fn realpath_native(path: &str) -> Result<(String, bool), String> {
    if path.contains('\0') {
        return Err("TypeError: path must not contain null bytes".to_string());
    }
    let resolved = std::fs::canonicalize(path)
        .map_err(|e| format!("ENOENT: {e}, realpath '{path}'"))?
        .to_string_lossy()
        .into_owned();
    Ok((resolved, cfg!(windows)))
}

fn contains_canonical(root: &str, candidate: &str, win32: bool) -> bool {
    if win32 {
        let r: Vec<&str> = root.trim_matches('\\').split('\\').collect();
        let c: Vec<&str> = candidate.trim_matches('\\').split('\\').collect();
        r.len() <= c.len()
            && r.iter()
                .zip(c.iter())
                .all(|(a, b)| a == b || a.to_lowercase() == b.to_lowercase())
    } else {
        root == candidate
            || (root == "/" && candidate.starts_with('/'))
            || (candidate.starts_with(root) && candidate.as_bytes().get(root.len()) == Some(&b'/'))
    }
}

/// Port of `isTempRootInsideWorkspace` (`packages/sandbox/sandbox-windows-acl/src/path-boundary.ts:24`).
pub fn is_temp_root_inside_workspace(
    workspace_root: String,
    temp_root: String,
) -> Result<bool, String> {
    let (real_root, is_win32) = realpath_native(&workspace_root)?;
    let (real_temp, _) = realpath_native(&temp_root)?;
    Ok(contains_canonical(&real_root, &real_temp, is_win32))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn canonical_containment_handles_win32_and_posix() {
        assert!(contains_canonical(r"C:\a\b", r"C:\a\b", true));
        assert!(contains_canonical(r"C:\a\b", r"C:\a\B\c", true));
        assert!(contains_canonical(r"C:\", r"C:\sub", true));
        assert!(!contains_canonical(r"C:\a\b", r"C:\a\bc", true));
        assert!(!contains_canonical(r"C:\a\b", r"C:\a", true));
        assert!(!contains_canonical(r"C:\a", r"D:\a", true));
        assert!(contains_canonical("/a/b", "/a/b/c", false));
        assert!(!contains_canonical("/a/b", "/a/bc", false));
        assert!(contains_canonical("/", "/a", false));
    }

    #[test]
    fn resolves_real_and_missing_paths() {
        let base = std::env::temp_dir().join("ds_path_bound_rs_test");
        let child = base.join("nested");
        let _ = std::fs::create_dir_all(&child);
        let b = base.to_string_lossy().into_owned();
        let c = child.to_string_lossy().into_owned();
        assert_eq!(
            is_temp_root_inside_workspace(b.clone(), b.clone()),
            Ok(true)
        );
        assert_eq!(
            is_temp_root_inside_workspace(b.clone(), c.clone()),
            Ok(true)
        );
        assert_eq!(is_temp_root_inside_workspace(c, b.clone()), Ok(false));
        assert!(is_temp_root_inside_workspace(format!("{b}/no-such-dir"), b).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
