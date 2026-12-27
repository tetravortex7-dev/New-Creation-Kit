import re,sys
from pathlib import Path

root=Path(sys.argv[1])
def read(key):
    b=(root/(key+'.txt')).read_bytes()
    return b.decode('utf-16' if b[:2]==b'\xff\xfe' else 'utf-8-sig').splitlines()

def catalog(key):
    rows=read(key)
    out={}
    for row in rows:
        m=re.search(r'^\d+ \d+ [\d,-]+ (.*?) \|  \| Form ID: ([0-9A-F]{8});',row)
        if m:
            name,id=m.groups()
            assert id not in out
            out[id]=(name,'HARDCODED' in row)
    print(key,len(out),len(rows),sum(v[1] for v in out.values()))
    assert len(out)==len(rows)-1
    return out

def members(key):
    rows=read(key)
    out=[]
    for row in rows:
        m=re.search(r'^\d+ \d+ [\d,-]+ (\d+) \|  \| Type: (\w+); EditorID: (.*?); NumericID: ([0-9A-F]{8})$',row)
        if m:
            i,kind,name,id=m.groups()
            assert int(i)==len(out)
            out.append((i,kind,name,id))
    print(key,len(out),len(rows),len(set(x[3] for x in out)))
    assert len(out)==len(rows)-1
    return out
empty=catalog('empty-av')
assert len(empty)==204 and all(v[1] for v in empty.values())
hc=members('base-hc')
assert hc==members('four-hc')
kg=members('four-kg')
assert len(hc)==9 and len(kg)==523
assert set(empty)<={row[3] for row in kg}
assert {row[3] for row in hc}.isdisjoint(catalog('empty-global'))
for run in ['base','four']:
    lists=catalog(run+'-flst')
    assert lists['00000876'][0]=='HC_Rules'
    if run=='four':assert lists['03006349'][0]=='kgSIM_AVTester'
    globs=catalog(run+'-global')
    av=catalog(run+'-av')
    for i,kind,name,id in hc+kg:
        assert (globs if kind=='GLOB' else av)[id][0]==name,(id,name)
    assert all(av[id]==row for id,row in empty.items())
out=['List\tIndex\tType\tNumericID\tEditorID\tBeforeESM']
for owner,rows in [('HC_Rules',hc),('kgSIM_AVTester',kg)]:
    for i,kind,name,id in rows:
        out.append('\t'.join([owner,i,kind,id,name,empty.get(id,('-',))[0]]))
(root/'native.tsv').write_bytes(('\n'.join(out)+'\n').encode())
