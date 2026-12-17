import re
base = 'D:/VibeCodeProject/AndroidCode/.worktrees/swarm-audit/'
src = open(base + '.agent/evidence/AUDIT/disallowed-methods-grep.log', encoding='utf-8').read().strip().split('\n')
for row in src:
    m = re.match(r'(.+?):(\d+):(.*)', row)
    f, n, rest = m.group(1), int(m.group(2)), m.group(3)
    lines = open(base + f, encoding='utf-8').read().split('\n')
    # enclosing fn: search upward
    enc = None
    for j in range(n - 1, -1, -1):
        mm = re.match(r'\s*(?:pub(?:\([a-z]+\))? )?(?:async )?(?:unsafe )?fn ([A-Za-z0-9_]+)', lines[j])
        if mm:
            enc = '%s@%d' % (mm.group(1), j + 1)
            break
    tag = re.search(r'ALLOWLIST\(runtime-4-tier\): (.*)$', rest)
    print('=== %s:%d | tag=%s | enclosing_fn=%s' % (f.replace('rust/crates/ac-tools/src/', ''), n, tag.group(1) if tag else '?', enc))
    for k in range(n, min(n + 4, len(lines))):
        print('   %d: %s' % (k + 1, lines[k].rstrip()[:150]))
