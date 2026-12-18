p = 'D:/VibeCodeProject/AndroidCode/.worktrees/swarm-clippy/rust/crates/ac-agent/tests/p2_03_remote_worktree_tests.rs'
s = open(p, 'rb').read().decode()
old = '    SftpFs, SshAuth, SshConnectConfig, SshCore, WorkspaceFs, WsPath,\r\n'
new = '    SshAuth, SshConnectConfig, SshCore,\r\n'
assert old in s
open(p, 'wb').write(s.replace(old, new, 1).encode())
print('ok')
