# FIX-5 (S2) - ralph verify on a remote workspace

root_cause: ralph is remote_safe=true. Its verify action ran commands through ExecutionBackend::exec_command with cwd = local current_cwd, but the SSH backend ignores CommandSpec::cwd (build_remote_command cds to remote_workspace_root). After cd sub, verify commands still ran at the workspace root on the host (AUDIT-TABLES point 11, A3 of P2-03).

fix: tools_dispatch.rs adds remote_cwd_rel() and ralph verify prefixes the script with cd ./<rel> on remote workspaces, same mechanism as shell_exec. Local workspaces unchanged.

test: rust/crates/ac-agent/tests/fix_5_remote_ralph_verify_tests.rs (real Docker openssh-server :22229)
- before.exit = 101 (verify after cd sub printed the workspace root)
- after.exit = 0 (2 passed)
- regress.exit = 0 (lib, fix_2/3/4/5, production_features, wave_b, agent_loop, p1_05 gate, p2_03 cd and jobs, bug_3, bug_4)
- fmt-regressions.exit = 0, anti-fake.exit = 0, check-invariants.exit = 0, play-compliance.exit = 0

reviewed, no change needed (AUDIT point 11): work_brief, work_report, propose_change, preview, get_preview_errors, preview_console_logs, runtime_status only use memory, preview_store or WorkspaceFs. is_dir at tools_dispatch 5673, 6383, 7228 sit behind the remote gate.

open, S3, not changed here (AUDIT point 3): spill_dir, economizer_state_path and economizer_transcript_path (tools_dispatch.rs ctor) and CrewCoordinator crew_state.json / cron_schedules.json are derived from workspace_root/.androidcode, which on a remote workspace is the local placeholder dir. Design 0.3 group (b) wants the app data dir. No host file is touched. p2_03_remote_checkpoint_tests treats .androidcode as app-internal metadata.

not done: clippy -D warnings ac-agent --lib = 3 type_complexity errors, baseline B-03. Not verified on a real Android device.
