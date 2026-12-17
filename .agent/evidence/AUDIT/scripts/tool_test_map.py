import re, glob, os
root = 'D:/VibeCodeProject/AndroidCode/.worktrees/swarm-audit/rust/crates'
log = 'D:/VibeCodeProject/AndroidCode/.worktrees/swarm-audit/.agent/evidence/AUDIT/tool-remote-safe-list.log'
tools = []
for l in open(log, encoding='utf-8'):
    p = l.strip().split('|')
    if len(p) >= 4:
        tools.append((p[0], p[1], p[3]))
# live test files = tests that reference the SSH env var
files = []
for f in glob.glob(root + '/*/tests/**/*.rs', recursive=True):
    t = open(f, encoding='utf-8', errors='replace').read()
    if 'ANDROIDCODE_TEST_SSH' in t:
        files.append(f)
print('LIVE TEST FILES (reference ANDROIDCODE_TEST_SSH):')
for f in sorted(files):
    print('  ', os.path.relpath(f, root).replace(os.sep, '/'))
# split each file into fns
fnmap = {}
for f in files:
    lines = open(f, encoding='utf-8', errors='replace').read().split('\n')
    cur = None
    buf = {}
    attrs = {}
    last_attrs = []
    for i, l in enumerate(lines):
        if l.strip().startswith('#['):
            last_attrs.append(l.strip())
        m = re.match(r'\s*(?:pub )?(?:async )?fn ([A-Za-z0-9_]+)', l)
        if m and not l.startswith('    '):
            cur = m.group(1)
            buf[cur] = []
            attrs[cur] = list(last_attrs)
            last_attrs = []
        elif m:
            last_attrs = []
        if cur:
            buf[cur].append(l)
    fnmap[f] = (buf, attrs)
print()
print('TOOL|remote_safe|file|live_test_fns_mentioning_tool_literal')
for src, name, rs in tools:
    hits = []
    for f, (buf, attrs) in fnmap.items():
        for fn, body in buf.items():
            txt = '\n'.join(body)
            if ('"%s"' % name) in txt and any(a.startswith('#[tokio::test') or a.startswith('#[test') for a in attrs[fn]):
                hits.append('%s::%s' % (os.path.basename(f), fn))
    print('%s|%s|%s|%s' % (name, rs, src, '; '.join(hits) if hits else 'NONE'))
