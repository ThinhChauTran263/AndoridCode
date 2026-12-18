import re, sys
base = 'D:/VibeCodeProject/AndroidCode/.worktrees/swarm-audit/rust/crates/ac-tools/src/'
for fn in ['lib.rs', 'connectors.rs']:
    lines = open(base + fn, encoding='utf-8').read().split('\n')
    cur = None
    for i, l in enumerate(lines, 1):
        m = re.search(r'name: "([^"]+)"\.into\(\)', l)
        if m:
            cur = (m.group(1), i)
        m2 = re.search(r'remote_safe: (true|false)', l)
        if m2 and cur:
            print('%s|%s|%d|remote_safe=%s@%d' % (fn, cur[0], cur[1], m2.group(1), i))
            cur = None
    if cur:
        print('%s|%s|%d|NO_REMOTE_SAFE_FOUND' % (fn, cur[0], cur[1]))
