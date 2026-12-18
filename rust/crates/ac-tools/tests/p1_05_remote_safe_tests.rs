use ac_backend::{BackendErrorCode, Capabilities};
use ac_tools::{
    builtin_tool_definitions, builtin_tool_definitions_for_caps, check_tool_remote_safety,
    connector_tool_definitions_for_enabled, is_remote_safe_tool,
};
use std::collections::HashSet;

#[test]
fn every_builtin_tool_declares_remote_safe_and_hides_local_only_tools_on_remote_caps() {
    let all = builtin_tool_definitions();
    assert!(!all.is_empty());

    let local_caps = Capabilities::LOCAL_FS | Capabilities::PLAY_ALLOWED;
    let remote_caps = Capabilities::PLAY_ALLOWED | Capabilities::PERSISTENT_PTY;

    let visible_local = builtin_tool_definitions_for_caps(local_caps);
    assert_eq!(
        visible_local.len(),
        all.len(),
        "local workspace should expose all built-in tools"
    );

    let visible_remote = builtin_tool_definitions_for_caps(remote_caps);
    let remote_names: HashSet<&str> = visible_remote.iter().map(|t| t.name.as_str()).collect();

    // Local-FS-dependent tools MUST be hidden when Capabilities::LOCAL_FS is absent.
    // (P2-03 TEST_CHANGED: grep/glob/list_dir/git_status/git_diff were migrated to WorkspaceFs
    // per Thiết kế §0.3 and moved to the remote-safe list below; see DECISIONS.md D-007.
    // P2-03 lát 2 TEST_CHANGED: job_output/job_list/job_kill now run on the remote host
    // (ac-agent remote_jobs, live test p2_03_remote_jobs_tests) and moved below; see D-009.
    // P2-03 lát 3 TEST_CHANGED: repo_map now lists/reads via WorkspaceFs (live test
    // p2_03_remote_repo_map_tests) and moved below; see D-010.
    // P2-03 lát 4 TEST_CHANGED: revert_stage/revert_redo now restore through
    // CheckpointStore::restore_file_fs on WorkspaceFs (live test
    // p2_03_remote_checkpoint_tests) and moved below; see D-011.
    // P2-03 lát 5 TEST_CHANGED: open_document/search_document now read bytes through
    // WorkspaceFs (live test p2_03_remote_document_tests) and moved below; see D-012.
    // P2-03 lát 6 TEST_CHANGED: apply_patch/multi_edit now read/write through WorkspaceFs
    // (live test p2_03_remote_edit_tests) and moved below; see D-013.)
    // P2-03 lát 7 TEST_CHANGED: enter_worktree/exit_worktree now run git on the host via
    // WorkspaceFs::git_exec (live test p2_03_remote_worktree_tests) and moved below; see D-017.
    {
        let local_only = "lsp";
        assert!(
            !is_remote_safe_tool(local_only),
            "tool '{local_only}' must be marked remote_safe=false until migrated"
        );
        assert!(
            !remote_names.contains(local_only),
            "tool '{local_only}' must be hidden on remote workspaces"
        );
    }

    // Backend-mediated & non-FS tools remain visible on remote workspaces.
    for safe in [
        "read_file",
        "write_file",
        "grep",
        "glob",
        "list_dir",
        "git_status",
        "git_diff",
        "shell_exec",
        "job_output",
        "job_list",
        "job_kill",
        "repo_map",
        "revert_stage",
        "revert_redo",
        "open_document",
        "search_document",
        "read_image",
        "apply_patch",
        "multi_edit",
        "web_fetch",
        "ask_user",
        "memory_query",
        "todowrite",
    ] {
        assert!(
            is_remote_safe_tool(safe),
            "tool '{safe}' should be remote_safe=true"
        );
        assert!(
            remote_names.contains(safe),
            "tool '{safe}' should stay visible on remote workspaces"
        );
    }
}

#[test]
fn direct_invocation_of_non_remote_safe_tool_returns_unsupported_on_remote_workspace() {
    let remote_caps = Capabilities::NODE | Capabilities::GLIBC;
    // P2-03 TEST_CHANGED: example tool switched from `grep` (migrated) to `repo_map`, then (lát 3,
    // D-010: repo_map migrated) to `lsp`, which still needs the local filesystem.
    let err = check_tool_remote_safety("lsp", remote_caps)
        .expect_err("calling local-only tool on remote workspace must fail");
    match err {
        ac_backend::BackendError::Coded { code, message } => {
            assert_eq!(code, BackendErrorCode::UnsupportedOnRemoteWorkspace);
            assert!(
                message.contains("lsp"),
                "error message must mention tool name: {message}"
            );
        }
        other => panic!("expected Coded error, got {other:?}"),
    }

    // Same tool succeeds gate on local workspace.
    assert!(check_tool_remote_safety("lsp", Capabilities::LOCAL_FS).is_ok());

    // Remote-safe tool succeeds gate on remote workspace.
    assert!(check_tool_remote_safety("read_file", remote_caps).is_ok());
}

#[test]
fn builtin_definitions_remote_safe_field_matches_helper() {
    for def in builtin_tool_definitions() {
        assert_eq!(
            def.remote_safe,
            is_remote_safe_tool(&def.name),
            "ToolDefinition.remote_safe drifted from is_remote_safe_tool for '{}'",
            def.name
        );
    }
}

#[test]
fn connector_tools_declare_remote_safe_true() {
    let enabled: HashSet<String> = ["android.calendar".to_string()].into_iter().collect();
    let tools = connector_tool_definitions_for_enabled(&enabled);
    assert!(!tools.is_empty());
    assert!(tools.iter().all(|t| t.remote_safe));
}
