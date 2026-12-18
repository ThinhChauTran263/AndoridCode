cd D:/VibeCodeProject/AndroidCode/.worktrees/swarm-audit/rust
export CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
export ANDROIDCODE_TEST_SSH_PORT=22233
export ANDROIDCODE_TEST_SSH_KEY=D:/VibeCodeProject/AndroidCode/.worktrees/swarm-audit/.agent/tmp/ssh-audit/id_ed25519
export ANDROIDCODE_TEST_SSH_REQUIRED=1
export ANDROIDCODE_TEST_SSH_CONTAINER=ac-audit-sshd
E=../.agent/evidence/AUDIT
: > $E/rerun-ac-agent-tools-exit-codes.log
for pair in 'ac-tools p1_05_remote_safe_tests' 'ac-agent p1_05_remote_tool_gate_tests' 'ac-agent bug_3_remote_read_write_tool_tests' 'ac-agent bug_4_remote_shell_exec_tests' 'ac-agent p2_03_remote_search_git_tools_tests' 'ac-agent p2_03_remote_jobs_tests' 'ac-agent p2_03_remote_repo_map_tests' 'ac-agent p2_03_remote_checkpoint_tests' 'ac-agent p2_03_remote_document_tests' 'ac-agent p2_03_remote_edit_tests' 'ac-agent p2_03_remote_cd_tests' 'ac-agent p2_03_remote_worktree_tests'; do
  set -- $pair
  cargo test -j 2 -p $1 --test $2 -- --test-threads=1 > $E/rerun-$2.log 2>&1
  echo "$2 exit=$?" >> $E/rerun-ac-agent-tools-exit-codes.log
done
echo ALLDONE >> $E/rerun-ac-agent-tools-exit-codes.log
