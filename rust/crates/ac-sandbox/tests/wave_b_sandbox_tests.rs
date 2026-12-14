//! Wave B integration tests for `ac-sandbox`:
//! - `ac_ported_opencode::shell_ast` compound command splitting in `ApprovalPolicy`
//! - `ac_ported_deepseek::blast_radius` destructive command classification + dry-run hints
//! - `ac_ported_zcode::gated::plan_mode_policy` plan-mode write confinement to `.androidcode/plans/*`

use ac_sandbox::{
    analyze_shell_command, classify_blast_radius, format_blast_radius_deny, is_plan_artifact_path,
    parse_blast_radius_report, resolve_plan_mode_transition, ApprovalPolicy, ApprovalRequirement,
    ManagedEffect, ManagedPolicyStatement, PermissionEffect, PermissionRule, RiskLevel,
};

#[test]
fn shell_ast_splits_chains_pipes_and_subshells_never_fooled_by_safe_prefix() {
    let policy = ApprovalPolicy {
        session_auto_approve_shell: true,
        read_only_mode: false,
    };

    // Classic bypass attempt: benign prefix chained with destructive command
    let chained = policy.evaluate_tool("shell_exec", "echo hi && rm -rf /", false);
    assert!(
        matches!(
            chained,
            ApprovalRequirement::NeedsApproval {
                risk: RiskLevel::High,
                ref reason
            } if reason.contains("Blast Radius") && reason.contains("dry-run")
        ),
        "echo hi && rm -rf / MUST require high-risk approval; got: {chained:?}"
    );

    // Pipe into dangerous argv command (`sed -i`)
    let piped = policy.evaluate_tool("shell_exec", "echo ok | sed -i 's/a/b/' src/lib.rs", false);
    assert!(
        matches!(
            piped,
            ApprovalRequirement::NeedsApproval {
                risk: RiskLevel::High,
                ..
            }
        ),
        "piped sed -i must require high-risk approval; got: {piped:?}"
    );

    // Semicolon-chained command hitting a permission Deny rule on second subcommand
    let deny_rules = vec![PermissionRule::new(
        "shell_exec",
        "npm publish*",
        PermissionEffect::Deny,
    )];
    let denied = policy.evaluate_with_rules(
        "shell_exec",
        "echo building; npm publish --access public",
        false,
        &deny_rules,
        &[],
    );
    assert!(
        matches!(denied, ApprovalRequirement::Forbidden { .. }),
        "chained denied subcommand must be Forbidden; got: {denied:?}"
    );

    // Managed policy deny catches subcommand hidden inside `&&`
    let managed = vec![ManagedPolicyStatement {
        action: "tool.use".into(),
        resource: "shell_exec:git push*".into(),
        effect: ManagedEffect::Deny,
        message: Some("Pushes disabled".into()),
    }];
    let managed_res = policy.evaluate_with_rules(
        "shell_exec",
        "git status && git push origin main",
        false,
        &[],
        &managed,
    );
    assert!(
        matches!(managed_res, ApprovalRequirement::Forbidden { ref reason } if reason.contains("Pushes disabled")),
        "managed deny must catch subcommand in chain; got: {managed_res:?}"
    );

    // Opaque dynamic execution (unterminated quote / eval) is NEVER auto-approved,
    // and is Forbidden when a shell deny rule is configured!
    let opaque_ask = policy.evaluate_tool("shell_exec", "echo \"unterminated", false);
    assert!(matches!(
        opaque_ask,
        ApprovalRequirement::NeedsApproval {
            risk: RiskLevel::High,
            ..
        }
    ));
    let opaque_deny =
        policy.evaluate_with_rules("shell_exec", "echo \"unterminated", false, &deny_rules, &[]);
    assert!(matches!(opaque_deny, ApprovalRequirement::Forbidden { .. }));

    // Safe compound read-only commands auto-approve cleanly when session_auto_approve_shell is true
    let safe_chain = policy.evaluate_tool("shell_exec", "git status && cargo test", false);
    assert_eq!(safe_chain, ApprovalRequirement::AutoApprove);

    let analysis = analyze_shell_command("git status && npm test | head -n 5", ".");
    assert!(!analysis.is_opaque);
    assert_eq!(analysis.subcommands.len(), 3);
}

#[test]
fn blast_radius_classifies_destructive_commands_and_provides_dry_run_hints() {
    let del = classify_blast_radius("echo prep && rm -rf ./dist").expect("delete blast radius");
    assert_eq!(del.kind, "delete");
    assert_eq!(del.risk, RiskLevel::High);
    assert_eq!(del.delete_target.as_deref(), Some("./dist"));
    assert!(del.dry_run_hints.iter().any(|h| h.contains("du -sh ./dist")));

    let reset = classify_blast_radius("git reset --hard HEAD~1").expect("reset");
    assert_eq!(reset.kind, "reset");
    assert!(reset.dry_run_hints.iter().any(|h| h.contains("git status")));

    let fpush = classify_blast_radius("git push origin main --force").expect("force-push");
    assert_eq!(fpush.kind, "force-push");
    assert!(fpush.dry_run_hints.iter().any(|h| h.contains("git log")));

    let mig = classify_blast_radius("prisma migrate deploy").expect("migrate");
    assert_eq!(mig.kind, "migrate");

    assert!(classify_blast_radius("cargo test --lib").is_none());

    let report = parse_blast_radius_report(
        "reset",
        "discard uncommitted changes",
        "git reset --hard",
        "/ws",
        " M src/lib.rs\n M Cargo.toml\n",
        None,
    )
    .expect("parse report");
    assert!(
        report["summary"]
            .as_str()
            .unwrap_or("")
            .contains("2 file(s)"),
        "{report}"
    );
    let deny = format_blast_radius_deny("delete 42 files under ./dist");
    assert!(deny.contains("Blast Radius held this command"));
    assert!(deny.contains("delete 42 files under ./dist"));
}

#[test]
fn plan_mode_policy_allows_only_plan_artifacts_and_governs_transitions() {
    assert!(is_plan_artifact_path(".androidcode/plans/auth-redesign.md"));
    assert!(is_plan_artifact_path("./.androidcode/plans/nested/step1.md"));
    assert!(!is_plan_artifact_path("src/main.rs"));
    assert!(!is_plan_artifact_path(".androidcode/plans/../secret.rs"));
    assert!(!is_plan_artifact_path("/etc/passwd"));
    assert!(!is_plan_artifact_path(".androidcode/plans/"));

    let policy = ApprovalPolicy {
        session_auto_approve_shell: true,
        read_only_mode: true,
    };

    // In `plan` mode: writing inside `.androidcode/plans/*` is ALLOWED
    assert_eq!(
        policy.evaluate_tool_in_mode("write_file", ".androidcode/plans/design.md", false, "plan"),
        ApprovalRequirement::AutoApprove
    );
    assert_eq!(
        policy.evaluate_tool_in_mode("apply_patch", ".androidcode/plans/design.md", false, "plan"),
        ApprovalRequirement::AutoApprove
    );

    // In `plan` mode: editing workspace source files or running shell commands is FORBIDDEN
    assert!(matches!(
        policy.evaluate_tool_in_mode("write_file", "src/lib.rs", false, "plan"),
        ApprovalRequirement::Forbidden { ref reason } if reason.contains(".androidcode/plans/*")
    ));
    assert!(matches!(
        policy.evaluate_tool_in_mode("apply_patch", ".androidcode/plans/ok.md, src/lib.rs", false, "plan"),
        ApprovalRequirement::Forbidden { .. }
    ));
    assert!(matches!(
        policy.evaluate_tool_in_mode("shell_exec", "echo hi", false, "plan"),
        ApprovalRequirement::Forbidden { .. }
    ));

    // In `explore` mode: even `.androidcode/plans/*` is FORBIDDEN
    assert!(matches!(
        policy.evaluate_tool_in_mode("write_file", ".androidcode/plans/design.md", false, "explore"),
        ApprovalRequirement::Forbidden { .. }
    ));

    // `enter_plan_mode` always allows; `exit_plan_mode` is denied outside plan mode & allowed inside
    assert_eq!(
        policy.evaluate_tool_in_mode("enter_plan_mode", "", false, "build"),
        ApprovalRequirement::AutoApprove
    );
    assert!(matches!(
        policy.evaluate_tool_in_mode("exit_plan_mode", "", false, "build"),
        ApprovalRequirement::Forbidden { ref reason } if reason.contains("mode.plan.exitOnly")
    ));
    assert_eq!(
        policy.evaluate_tool_in_mode("exit_plan_mode", "", false, "plan"),
        ApprovalRequirement::AutoApprove
    );

    let dec = resolve_plan_mode_transition("exit_plan_mode", "build", Some(false))
        .expect("transition")
        .expect("deny decision");
    assert_eq!(dec["behavior"], "deny");
    assert_eq!(dec["ruleId"], "mode.plan.exitOnly");
}
