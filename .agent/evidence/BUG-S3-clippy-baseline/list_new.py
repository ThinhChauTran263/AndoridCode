import json, re, sys
EV = sys.argv[1]
new = set(tuple(l.rstrip('\r').split('|')) for l in open(EV + '/new-distinct.txt', encoding='utf-8').read().split('\n') if l.strip())
print('new keys', len(new))
seen = {}
for l in open(EV + '/head-clippy.json', encoding='utf-8', errors='replace'):
    if not l.startswith('{'):
        continue
    try:
        o = json.loads(l)
    except Exception:
        continue
    if o.get('reason') != 'compiler-message':
        continue
    m = o['message']
    sp = [s for s in m.get('spans', []) if s.get('is_primary')]
    if not sp:
        continue
    code = (m.get('code') or {}).get('code') or '-'
    f = sp[0]['file_name'].replace('\\', '/')
    pid = o['package_id']
    mm = re.search(r'#(?:([^@\s]+)@)?', pid)
    crate = mm.group(1) if mm and mm.group(1) else pid.split(' ')[0]
    msg = re.sub(r'\s+', ' ', m['message']).strip()
    if any((c, code, f, msg) in new for c in ("ac-agent", "ac-backend", "ac-daemon")):
        t = sp[0]['text'][0]['text'].strip()[:110] if sp[0].get('text') else ''
        seen.setdefault((f, code, msg), set()).add((sp[0]['line_start'], sp[0]['column_start'], t))
for k, v in sorted(seen.items()):
    print('##', k[0], k[1], '| n=', len(v))
    for x in sorted(v)[:60]:
        print('   ', x)
