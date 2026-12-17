import re
src=open('rust/crates/ac-agent/src/tools_dispatch.rs',encoding='utf-8',errors='replace').read().split('\n')
arms=set()
for i in range(5412,6760):
    m=re.match(r'^ {12}(("[a-z_.]+"\s*\|?\s*)+)(if [^=]*)?=>',src[i])
    if m:
        for n in re.findall(r'"([a-z_.]+)"',m.group(1)): arms.add(n)
lst=[l.split('|') for l in open('.agent/evidence/AUDIT/tool-remote-safe-list.log',encoding='utf-8').read().split('\n') if l.strip()]
names=[x[1] for x in lst]
builtin=[x[1] for x in lst if x[0]=='lib.rs']
print('registered total',len(names),'builtin',len(builtin),'connector',len(names)-len(builtin))
print('true',sum(1 for x in lst if 'true' in x[3]),'false',sum(1 for x in lst if 'false' in x[3]))
print('dup names',[n for n in set(names) if names.count(n)>1])
print('arms not in builtin list:',sorted(arms-set(builtin)))
print('builtin not in arms:',sorted(set(builtin)-arms))
