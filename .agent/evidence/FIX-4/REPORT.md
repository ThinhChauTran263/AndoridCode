# FIX-4 (S2) - delegate_subagent on a remote workspace

root_cause: delegate_subagent is remote_safe=true but resolve_subagent_profile -> discover_subagent_profiles scanned workspace_root/.androidcode/agents and .claude/agents with std::fs (read_dir, read_to_string). On an SSH workspace that is the local placeholder dir, so host profiles were unknown and local decoys visible (AUDIT-TABLES point 3, A3 of P2-03, I-5).

fix: subagents.rs adds discover_subagent_profiles_remote / resolve_subagent_profile_remote (WorkspaceFs list+read, cap 100 files). SubagentRunner uses them when the backend has no LOCAL_FS. Built-in profiles and plugin agent dirs still come from the app side. Local workspaces keep the old path.

test: rust/crates/ac-agent/tests/fix_4_remote_delegate_subagent_tests.rs (real Docker openssh-server :22229, scripted LLM)
- before.exit = 101 (Unknown subagent role remote-inspector)
- after.exit = 0 (2 passed)
- regress.exit = 0 (lib, fix_2/3/4, production_features, wave_b, agent_loop, p1_05 gate, p2_03 cd, bug_3)
- fmt-regressions.exit = 0, anti-fake.exit = 0, check-invariants.exit = 0, play-compliance.exit = 0
- grep-remote-subagent-discovery.log: 0 hits
- ac-daemon: first run daemon.exit = 101 (E0786 paging file too small, resource error, no test ran); retry with -j 2 daemon-retry.exit = 0 (14 targets ok)

risks: drive D: is 100 percent full (5.6 GB free), builds can fail with paging-file errors; clean target/ before the final G-FULL. clippy -D warnings ac-agent --lib = 3 type_complexity errors, baseline B-03 (not FIX-4). Not verified on a real Android device.
