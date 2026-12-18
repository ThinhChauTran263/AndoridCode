# FIX-3 (S2) - use_skill on a remote workspace

root_cause: use_skill is remote_safe=true but load_skill_content_with_extra_dirs scanned workspace_root with std::fs (read_dir, canonicalize, read_to_string). On an SSH workspace that is the local placeholder dir, so host skills were invisible and local decoys visible (AUDIT-TABLES point 3, A3 of P2-03, I-5).

fix: skills.rs adds load_skill_content_remote(): when uses_remote_workspace_fs() workspace skills (.androidcode/skills, .agents/skills, .claude/skills, skills) are listed and read through WorkspaceFs (cap 200 reads). Plugin skill dirs and bundled built-in skills still come from the app side. Local workspaces keep the old path.

test: rust/crates/ac-agent/tests/fix_3_remote_use_skill_tests.rs (real Docker openssh-server :22229)
- before.exit = 101 (skill on host not found)
- after.exit = 0 (2 passed); final.exit = 0 (lib 10, fix_3 2, fix_2 2, production_features 17, wave_b 4)
- regress.exit = 0; fmt-regressions.exit = 0; anti-fake.exit = 0; check-invariants.exit = 0
- grep-remote-skill-loader.log: 1 hit, extra.is_dir() on app-side plugin dirs (not workspace files)

not done: delegate_subagent (discover_subagent_profiles still reads workspace_root/.androidcode/agents with std::fs) is NOT fixed here, see D-027. clippy -D warnings ac-agent --lib = 3 type_complexity errors, baseline B-03.
