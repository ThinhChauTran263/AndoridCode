#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ac_ported_opencode::context_usage::{
    bucket_for_source, classify_synthetic, classify_tool_call, estimate_tokens,
    is_global_agents_path, prompt_chars_per_token, route_system_update, BucketId, GlobalPaths,
};
use ac_ported_opencode::permission_policy::{
    evaluate, evaluate_all, has_deny, ignores_case, is_action_denied, is_universal_pattern,
    managed_decision, managed_save_denied, managed_tool_policy, reachable_effects, relevant,
    scoped_rules, wildcard_match, EvaluateOptions, ManagedEffect, ManagedPolicyStatement,
    ManagedToolDecision, ManagedToolRequest, PermissionEffect, PermissionRule, Policy,
};
use serde_json::json;

#[test]
fn wildcard_match_matches_upstream_12_case_parity_vector() {
    let cases: &[(&str, &str, bool, bool)] = &[
        ("git status", "git status *", false, true),
        ("git status --short", "git status *", false, true),
        ("git statusx", "git status *", false, false),
        ("src/main.rs", "src/*.ts", false, false),
        ("src\\app\\main.rs", "src/app/*.rs", false, true),
        ("a\nb", "a*b", false, true),
        ("a", "?", false, true),
        (".OPENCODE/config.json", ".opencode/*", true, true),
        ("", " *", false, true),
        (" foo", " *", false, true),
        ("git", "*", false, true),
        ("foo", " *", false, false),
    ];

    let actual: Vec<bool> = cases
        .iter()
        .map(|&(input, pattern, ic, _)| wildcard_match(input, pattern, ic))
        .collect();
    let expected: Vec<bool> = cases.iter().map(|&(_, _, _, exp)| exp).collect();
    assert_eq!(actual, expected);
}

#[test]
fn permission_policy_override_fallback_explicit_and_sound_analysis() {
    let defaults = Policy::from_rules(vec![
        PermissionRule::new("*", "*", PermissionEffect::Allow),
        PermissionRule::new("edit", "*.env", PermissionEffect::Deny),
        PermissionRule::new("shell", "git push *", PermissionEffect::Ask),
        PermissionRule::new("read", "/secret/*", PermissionEffect::Deny),
    ]);
    let saved = Policy::from_rules(vec![
        PermissionRule::new("shell", "git push *", PermissionEffect::Allow),
        PermissionRule::new("edit", "*.env", PermissionEffect::Allow),
    ]);
    let agent_override = vec![PermissionRule::new("bash", "*", PermissionEffect::Deny)];
    let policy = defaults.fallback(saved).override_with(agent_override);
    let posix = EvaluateOptions::posix();

    // Fallback settles `ask` -> `allow`
    assert_eq!(
        evaluate(&policy, "shell", "git push origin main", &posix).effect,
        PermissionEffect::Allow
    );
    // Fallback NEVER overrides `deny`
    assert_eq!(
        evaluate(&policy, "edit", ".env", &posix).effect,
        PermissionEffect::Deny
    );
    // Explicit action ignores blanket `*` allow and defaults to `ask`
    assert_eq!(
        evaluate(&policy, "artifact_publish", "dist/out.pdf", &posix).effect,
        PermissionEffect::Ask
    );
    // Multi-resource lattice: deny > ask > allow
    assert_eq!(
        evaluate_all(
            &policy,
            "read",
            &["/workspace/a.rs", "/secret/key.pem"],
            &posix
        ),
        PermissionEffect::Deny
    );
    // Sound reachability & whole-action deny
    assert!(is_action_denied(&policy, "bash"));
    assert!(!is_action_denied(&policy, "edit"));
    assert!(has_deny(&policy, "edit"));
    assert_eq!(
        reachable_effects(&policy, "bash"),
        BTreeSet::from([PermissionEffect::Deny])
    );
    assert!(is_universal_pattern("*"));
    assert!(is_universal_pattern("* *"));
    assert!(!is_universal_pattern(" *"));
    assert!(!relevant(&policy, "edit").is_empty());
    assert!(scoped_rules(&policy, "bash").is_empty());
    assert!(!scoped_rules(&policy, "edit").is_empty());
    assert!(ignores_case("read", Some("C:\\Users\\a.txt"), &posix));
    assert!(!ignores_case("read", Some("/etc/hosts"), &posix));
}

#[test]
fn managed_policy_precedence_and_opaque_shell_degradation() {
    let policies = vec![
        ManagedPolicyStatement {
            action: "tool.use".into(),
            resource: "shell:rm -rf *".into(),
            effect: ManagedEffect::Deny,
            message: Some("Blocked destructive shell command".into()),
        },
        ManagedPolicyStatement {
            action: "experimental.tool.auto".into(),
            resource: "edit:*".into(),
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
    let posix = EvaluateOptions::posix();

    assert_eq!(
        managed_decision(&policies, "tool.use", "shell:rm -rf /tmp/x", false),
        ManagedEffect::Deny
    );
    assert_eq!(
        managed_decision(&policies, "tool.use", "read:/tmp/x", false),
        ManagedEffect::Allow
    );

    let req_deny = ManagedToolRequest {
        action: "shell".into(),
        resources: vec!["rm -rf /tmp/x".into()],
        save: vec![],
        metadata: None,
    };
    assert_eq!(
        managed_tool_policy(&policies, &req_deny, &posix),
        Some(ManagedToolDecision::Deny {
            message: Some("Blocked destructive shell command".into())
        })
    );

    let req_opaque = ManagedToolRequest {
        action: "shell".into(),
        resources: vec!["eval $CMD".into()],
        save: vec![],
        metadata: Some(json!({"reason": "dynamic command substitution"})),
    };
    assert_eq!(
        managed_tool_policy(&policies, &req_opaque, &posix),
        Some(ManagedToolDecision::Ask)
    );

    let req_save = ManagedToolRequest {
        action: "shell".into(),
        resources: vec!["echo hi".into()],
        save: vec!["sudo apt update".into()],
        metadata: None,
    };
    assert!(managed_save_denied(&policies, &req_save, &posix));
}

#[test]
fn context_usage_classifies_sources_tools_synthetics_and_updates() {
    assert_eq!(estimate_tokens(350, 3.5), 100);
    assert_eq!(prompt_chars_per_token("core/codemode"), 3.5);
    assert_eq!(prompt_chars_per_token("core/instructions"), 4.0);
    assert_eq!(bucket_for_source("core/codemode"), BucketId::CmCatalog);
    assert_eq!(bucket_for_source("core/mcp-guidance"), BucketId::Mcp);
    assert_eq!(bucket_for_source("core/skill-guidance"), BucketId::Skills);
    assert_eq!(bucket_for_source("core/instructions"), BucketId::AgentsLocal);

    let ex_shell = classify_tool_call(
        "execute",
        None,
        Some(&json!({"toolCalls": [{"tool": "bash", "input": {"command": "cargo   test --lib"}}]})),
    );
    assert_eq!(ex_shell.cat, BucketId::Shell);
    assert_eq!(ex_shell.label, "cargo test --lib");
    assert!(!ex_shell.is_cm);

    let paths = GlobalPaths {
        home: "/data/user/0/app/home".into(),
        config: "/data/user/0/app/config".into(),
    };
    assert!(is_global_agents_path(
        "/data/user/0/app/home/.androidcode/ANDROIDCODE.md",
        &paths
    ));
    assert!(!is_global_agents_path("/workspace/AGENTS.md", &paths));

    let synthetics = classify_synthetic(
        "Subagent finished audit",
        None,
        Some(&json!({"source": "subagent"})),
        &paths,
    );
    assert_eq!(synthetics.len(), 1);
    assert_eq!(synthetics[0].cat, BucketId::Agents);
    assert_eq!(synthetics[0].label, "subagent");

    let routed = route_system_update(
        "New MCP server connected",
        Some(&json!({"instructionSources": ["core/mcp-guidance"]})),
    );
    assert_eq!(routed.len(), 1);
    assert_eq!(routed[0].cat, BucketId::Mcp);
}


#[test]
fn wave_b_tool_input_repair_parity() {
    use ac_ported_opencode::tool_input_repair::{
        format_repair_note, rename_cwd, repair_tool_input, resolve_tool_alias,
    };

    assert_eq!(resolve_tool_alias("bash".into()), Ok(Some("shell".into())));
    assert_eq!(resolve_tool_alias("Bash".into()), Ok(Some("shell".into())));
    assert_eq!(resolve_tool_alias("shell".into()), Ok(None));
    assert_eq!(
        rename_cwd(json!({"command": "ls", "cwd": "/tmp"})),
        Ok(json!({"command": "ls", "workdir": "/tmp"}))
    );
    assert_eq!(
        format_repair_note(
            "bash".into(),
            "shell".into(),
            "tools.shell".into(),
            true,
            true
        ),
        Ok(Some(
            "<tool-repair>\nThere is no \"bash\" tool, so this ran inside execute as tools.shell(input). Call it there next time.\n</tool-repair>".into()
        ))
    );

    let schema = json!({
        "type": "object",
        "properties": {
            "count": {"type": "integer"},
            "item": {"type": "object", "properties": {"enabled": {"type": "boolean"}}},
            "list": {"type": "array", "items": {"type": "integer"}}
        }
    });
    assert_eq!(
        repair_tool_input(
            "test".into(),
            json!("{\"count\":\"2\",\"item\":\"{\\\"enabled\\\":\\\"false\\\"}\",\"list\":\"[\\\"3\\\"]\"}"),
            schema
        ),
        Ok(json!({"count": 2, "item": {"enabled": false}, "list": [3]}))
    );
}

#[test]
fn wave_b_shell_ast_parity() {
    use ac_ported_opencode::shell_ast::{
        classify_shell_permissions, is_power_shell, parse_shell, scan, shell_args, shell_name,
    };

    assert_eq!(shell_name("/bin/zsh".into(), Some(false)), Ok("zsh".into()));
    assert_eq!(
        is_power_shell("C:\\Program Files\\PowerShell\\7\\pwsh.exe".into(), Some(true)),
        Ok(true)
    );
    assert_eq!(
        shell_args("/bin/zsh".into(), "ls".into(), Some(false)),
        Ok(vec!["+o".into(), "nomatch".into(), "-c".into(), "ls".into()])
    );

    assert_eq!(
        parse_shell(
            "export X=$(cd /outside; printf value); aws s3 ls".into(),
            "/bin/bash".into(),
            "/workspace".into(),
            json!({"home": "/home/dev"})
        ),
        Ok(json!({
            "kind": "parsed",
            "commands": [
                {"resource": "printf value", "save": "printf *"},
                {"resource": "aws s3 ls", "save": "aws s3 ls *"}
            ],
            "directories": ["/outside"]
        }))
    );

    assert_eq!(
        scan(
            "for f in locks/waiter-*(N); do echo \"${(P)f}\"; done".into(),
            Some("zsh".into())
        ),
        Ok(json!({
            "kind": "scanned",
            "commands": [{
                "resource": "echo \"${(P)f}\"",
                "words": ["echo", "${(P)f}"],
                "rawWords": ["echo", "\"${(P)f}\""]
            }]
        }))
    );

    assert_eq!(
        classify_shell_permissions(json!({
            "command": "echo \"unterminated",
            "program": "/bin/bash",
            "cwd": "/workspace",
            "hasShellDeny": false
        })),
        Ok(json!({
            "ok": true,
            "directories": [],
            "requests": [
                {"action": "external_directory", "resources": ["*"]},
                {"action": "shell", "resources": ["echo \"unterminated"], "metadata": {"reason": "unterminated-quote"}}
            ]
        }))
    );
}

#[test]
fn wave_b_form_engine_parity() {
    use ac_ported_opencode::form_engine::{is_active, validate_answer, validate_fields};

    let fields = json!([
        {"key": "a", "type": "boolean"},
        {"key": "b", "type": "string", "when": [{"key": "a", "op": "eq", "value": true}]},
        {"key": "c", "type": "string", "required": true, "when": [{"key": "b", "op": "neq", "value": "x"}]}
    ]);
    assert_eq!(validate_fields(fields.clone()), Ok(None));
    assert_eq!(
        is_active(
            json!({"key": "b", "type": "string", "when": [{"key": "a", "op": "eq", "value": true}]}),
            json!({"a": true})
        ),
        Ok(true)
    );
    let field_vec = match fields {
        serde_json::Value::Array(items) => items,
        _ => Vec::new(),
    };
    assert_eq!(
        validate_answer(field_vec.clone(), json!({"a": false})),
        Ok(None)
    );
    assert_eq!(
        validate_answer(field_vec, json!({"a": false, "b": "yes"})),
        Ok(Some("Form field is not active: b".into()))
    );
}

#[test]
fn wave_b_revert_plan_parity() {
    use ac_ported_opencode::revert_plan::{
        build_clear_restore, build_stage_restore, plan_revert,
    };

    let msgs = vec![
        json!({"sessionID": "ses_1", "id": "msg_1", "seq": 1, "type": "user"}),
        json!({"sessionID": "ses_1", "id": "msg_2", "seq": 2, "type": "assistant", "snapshot": {"start": "snap_1", "files": ["old name.txt", "new name.txt"]}}),
    ];
    assert_eq!(
        plan_revert(msgs.clone(), "ses_1".into(), "msg_1".into()),
        Ok(json!({
            "ok": true,
            "boundarySeq": 1,
            "files": [
                {"file": "old name.txt", "snapshot": "snap_1"},
                {"file": "new name.txt", "snapshot": "snap_1"}
            ]
        }))
    );
    assert_eq!(
        build_stage_restore(json!({
            "messages": msgs,
            "sessionID": "ses_1",
            "messageID": "msg_1",
            "capturedSnapshot": "snap_orig"
        })),
        Ok(json!({
            "ok": true,
            "boundarySeq": 1,
            "original": "snap_orig",
            "restore": [
                {"file": "old name.txt", "snapshot": "snap_1"},
                {"file": "new name.txt", "snapshot": "snap_1"}
            ],
            "diffPaths": ["old name.txt", "new name.txt"],
            "needsRestore": true,
            "needsDiff": true
        }))
    );
    assert_eq!(
        build_clear_restore(Some(json!({
            "messageID": "msg_1",
            "snapshot": "snap_orig",
            "files": ["old name.txt", "new name.txt"]
        }))),
        Ok(json!({
            "active": true,
            "shouldRestore": true,
            "restore": [
                {"file": "old name.txt", "snapshot": "snap_orig"},
                {"file": "new name.txt", "snapshot": "snap_orig"}
            ]
        }))
    );
}
