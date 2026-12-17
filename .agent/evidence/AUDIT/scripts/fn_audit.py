import re, glob, os
base = 'D:/VibeCodeProject/AndroidCode/.worktrees/swarm-audit/rust/crates/'
FORB = re.compile(r'std::fs::|tokio::fs::|WalkBuilder|Command::new|std::process::Command|tokio::process')
FN = re.compile(r'^[ ]*(pub([(][a-z]+[)])? )?(async )?(unsafe )?fn ([A-Za-z0-9_]+)')
SEL = re.compile(r'remote|_fs$|_fs_|_bytes$|from_sources|read_tool_file_bytes')
def end_of(lines, i):
    depth = 0
    started = False
    for j in range(i, len(lines)):
        code = lines[j].split('//')[0]
        for ch in code:
            if ch == '{':
                depth += 1
                started = True
            elif ch == '}':
                depth -= 1
        if started and depth <= 0:
            return j
        if (not started) and code.rstrip().endswith(';'):
            return j
    return len(lines) - 1
files = sorted(glob.glob(base + 'ac-agent/src/*.rs') + glob.glob(base + 'ac-tools/src/*.rs'))
print('## PART A: remote/_fs/pure-core fns and forbidden-pattern hits inside their bodies')
for f in files:
    lines = open(f, encoding='utf-8', errors='replace').read().split('\n')
    rel = os.path.relpath(f, base).replace(os.sep, '/')
    for i, l in enumerate(lines):
        m = FN.match(l)
        if m and SEL.search(m.group(5)):
            e = end_of(lines, i)
            hits = [(k + 1, lines[k].strip()[:110]) for k in range(i, e + 1) if FORB.search(lines[k]) and not lines[k].strip().startswith('//')]
            print('%s|%s|%d-%d|hits=%d' % (rel, m.group(5), i + 1, e + 1, len(hits)))
            for h in hits:
                print('      HIT %d: %s' % h)
print()
print('## PART B: every forbidden-pattern line in ac-agent/src with enclosing fn')
for f in sorted(glob.glob(base + 'ac-agent/src/*.rs')):
    lines = open(f, encoding='utf-8', errors='replace').read().split('\n')
    rel = os.path.relpath(f, base).replace(os.sep, '/')
    tstart = next((i for i, l in enumerate(lines) if l.strip() == '#[cfg(test)]'), len(lines))
    for i, l in enumerate(lines):
        if FORB.search(l) and not l.strip().startswith('//') and not l.strip().startswith('use '):
            enc = '?'
            for j in range(i, -1, -1):
                m = FN.match(lines[j])
                if m:
                    enc = '%s@%d' % (m.group(5), j + 1)
                    break
            print('%s:%d|%s|%s|%s' % (rel, i + 1, 'TEST' if i >= tstart else 'PROD', enc, l.strip()[:90]))
