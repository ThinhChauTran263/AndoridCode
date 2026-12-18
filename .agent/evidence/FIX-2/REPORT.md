# FIX-2 (S2) - enter_plan_mode / exit_plan_mode / present on a remote workspace

root_cause: three tools were declared remote_safe=true but their branches in tools_dispatch.rs still touched the LOCAL placeholder disk on an SSH workspace (AUDIT-TABLES point 1, rule A3 of P2-03, invariant I-5).
- enter_plan_mode: std::fs::create_dir_all(workspace_root/.androidcode/plans)
- exit_plan_mode: backend.write_file(local canonical path) (RemoteSshBackend refuses it) and std::fs::read_to_string for the plan readback
- present: canonical.exists() on the local path

fix: when uses_remote_workspace_fs() these branches use WorkspaceFs (write_atomic creates the parent dirs on the host, read, stat). Local workspaces keep the old code.

test: rust/crates/ac-agent/tests/fix_2_remote_plan_present_tests.rs (real Docker openssh-server :22229)
- before.log / before.exit = 101 (enter_plan_mode created .androidcode locally)
- after.log / after.exit = 0 ; final-fix2.exit = 0 (2 passed)
- regress-remote.exit = 0 (11 remote test targets), regress-tools.exit = 0, final-after-fmt.exit = 0 (wave_b 4, production_features 17)
- fmt-regressions.exit = 0, anti-fake.exit = 0, check-invariants.exit = 0
- grep-plan-present.log: 4 remaining local-disk lines, all inside the non-remote branch

not done: clippy -D warnings ac-agent --lib = 3 type_complexity errors, baseline B-03 (blame e5b16e544, lines 653/813/lib.rs:1042), not caused by FIX-2. use_skill / delegate_subagent (AUDIT point 3) still UNVERIFIED and not changed here.
