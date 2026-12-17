import json, re, sys, collections

def pkg(pid):
    m = re.search(r'#(?:([^@\s]+)@)?', pid)
    if m and m.group(1):
        return m.group(1)
    m = re.match(r'([^\s]+) ', pid)
    if m:
        return m.group(1)
    m = re.search(r'/([^/#@]+)[#@]', pid)
    return m.group(1) if m else pid

def load(path):
    items = []
    for line in open(path, encoding='utf-8', errors='replace'):
        line = line.strip()
        if not line.startswith('{'):
            continue
        try:
            o = json.loads(line)
        except Exception:
            continue
        if o.get('reason') != 'compiler-message':
            continue
        m = o['message']
        lvl = m.get('level')
        if lvl not in ('warning', 'error'):
            continue
        spans = [s for s in m.get('spans', []) if s.get('is_primary')]
        if not spans:
            continue
        code = (m.get('code') or {}).get('code') or '-'
        f = spans[0]['file_name'].replace('\\', '/')
        msg = re.sub(r'\s+', ' ', m['message']).strip()
        items.append(dict(crate=pkg(o.get('package_id', '?')), lint=code, file=f, msg=msg, level=lvl,
                          line=spans[0]['line_start'], target=o.get('target', {}).get('name', '?'),
                          kind='/'.join(o.get('target', {}).get('kind', [])), rendered=m.get('rendered', '')))
    return items

b = load(sys.argv[1]); h = load(sys.argv[2])
key = lambda i: (i['crate'], i['lint'], i['file'], i['msg'])
for name, s in (('baseline', b), ('head', h)):
    c = collections.Counter(i['level'] for i in s)
    print(f"{name}: total={len(s)} distinct={len(set(map(key, s)))} by_level={dict(c)}")
    cl = collections.Counter(i['lint'] for i in s)
    print('  top lints:', cl.most_common(8))
bs = set(map(key, b)); hs = set(map(key, h))
new = sorted(hs - bs); gone = sorted(bs - hs)
print(f'new_distinct={len(new)} gone_distinct={len(gone)}')
open(sys.argv[3], 'w', encoding='utf-8').write('\n'.join('|'.join(k) for k in new))
open(sys.argv[4], 'w', encoding='utf-8').write('\n'.join('|'.join(k) for k in gone))
print('--- NEW (head not in baseline):')
for k in new[:40]: print('  ', ' | '.join(k))
print('--- GONE (first 10):')
for k in gone[:10]: print('  ', ' | '.join(k))
print('--- HEAD errors rendered (first 4 unique):')
seen = set()
for i in h:
    if i['level'] == 'error' and key(i) not in seen and len(seen) < 4:
        seen.add(key(i)); print(i['rendered'][:900])
