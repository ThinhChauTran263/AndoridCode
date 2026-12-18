import re, sys, os
ROOT = 'rust/crates/'
src_path = ROOT + 'ac-agent/src/tools_dispatch.rs'
L = open(src_path, encoding='utf-8', errors='replace').read().split('\n')
FORB = re.compile(r'std::fs::|tokio::fs::|WalkBuilder::new|Command::new|\.canonicalize\(|\.exists\(\)')
TOK = re.compile(r'uses_remote_workspace_fs|active_workspace_fs|resolve_path_from_cwd|resolve_ws_path_from_cwd|self\.workspace_root|self\.backend\.')
lst = [l.split('|') for l in open('.agent/evidence/AUDIT/tool-remote-safe-list.log', encoding='utf-8').read().split('\n') if l.strip()]
builtin = [x[1] for x in lst if x[0] == 'lib.rs']

def fn_body(name):
    out = []
    for i, l in enumerate(L):
        if re.search(r'\bfn ' + re.escape(name) + r'\b', l):
            depth = 0; started = False
            for j in range(i, len(L)):
                depth += L[j].count('{') - L[j].count('}')
                if '{' in L[j]: started = True
                out.append((j + 1, L[j]))
                if started and depth <= 0: break
            return out
    return None

arm_re = re.compile(r'^ {12}(("[a-z_.]+"\s*\|?\s*)+)(if [^=]*)?=>')
starts = []
for i in range(len(L)):
    m = arm_re.match(L[i])
    if m:
        for n in re.findall(r'"([a-z_.]+)"', m.group(1)):
            starts.append((i, n))
starts.sort()
ends = {}
for idx, (i, n) in enumerate(starts):
    nxt = starts[idx + 1][0] if idx + 1 < len(starts) else len(L)
    ends.setdefault(n, []).append((i, nxt))

for t in builtin:
    rng = ends.get(t, [])
    print('=== ' + t + ' arms=' + ','.join(str(a + 1) for a, b in rng))
    seen = set()
    for a, b in rng:
        body = L[a:min(b, a + 400)]
        for k, line in enumerate(body):
            s = line.strip()
            if s.startswith('//'):
                continue
            if FORB.search(line):
                print('   LOCAL-FS L%d: %s' % (a + k + 1, s[:100]))
            if re.search(r'uses_remote_workspace_fs|_remote\(', line):
                print('   REMOTE-GATE L%d: %s' % (a + k + 1, s[:100]))
            for m in re.finditer(r'self\.(exec_[a-z_0-9]+)\(', line):
                seen.add(m.group(1))
    for fnn in sorted(seen):
        b = fn_body(fnn)
        if not b:
            print('   CALLS %s (body not found)' % fnn); continue
        hits = [(n, l.strip()[:100]) for n, l in b if FORB.search(l) and not l.strip().startswith('//')]
        toks = sorted({m.group(0) for n, l in b for m in TOK.finditer(l)})
        gate = [n for n, l in b if re.search(r'uses_remote_workspace_fs', l)]
        print('   CALLS %s@%d-%d forbidden=%d gate=%s toks=%s' % (fnn, b[0][0], b[-1][0], len(hits), gate[:2], ','.join(toks)))
        for n, l in hits[:6]:
            print('       HIT L%d: %s' % (n, l))
