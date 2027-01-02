# Check the register without a Rust build

From the repository root, run the command below (Python 3 standard library + Git; no network, fixture files or generated output). This validates register **structure/evidence references**, not pending runtime behavior. If the register legitimately grows after this snapshot, update pinned counts and checks deliberately.

```sh
python3 -c 'from pathlib import Path; exec(Path("tasks/VERIFY.md").read_text().split("`"*3+"python\n",1)[1].split("\n"+"`"*3,1)[0])'
```

```python
from pathlib import Path
from collections import Counter
from urllib.parse import urlparse,unquote
import re, subprocess
root=Path.cwd()
read=lambda p:(root/p).read_text(encoding="utf-8")
def git(*args): return subprocess.check_output(["git",*args],text=True,encoding="utf-8").strip()
def check(ok,msg):
    if not ok: raise SystemExit(msg)
base="e0595bef879131607da12486b08cdb76ca43622c"
index=read("tasks/TASKS.md");hist=read("tasks/TASKS-COMPLETED.md");back=read("tasks/TASKS-BACKLOG.md")
done=re.findall(r'^<a id="nck-(\d{2,3})"></a>\n### NCK-\1 [—-] ',hist,re.M)
check(len(done)==101 and set(done)=={f"{i:02d}" for i in range(1,102)},"historical gaps")
for n,body in re.findall(r'<a id="nck-(\d{2,3})"></a>(.*?)(?=<a id="nck-|## Additional)',hist,re.S):
    sh=re.search('/commit/([a-f0-9]{40})',body)
    check(sh and subprocess.run(["git","merge-base","--is-ancestor",sh[1],"HEAD"]).returncode==0,f"{n}: acceptance source")
    check("**Actual historical verification:**" in body,f"{n}: missing evidence")
    check(f"TASKS-COMPLETED.md#nck-{n}" in index,f"{n}: not in index")
    target=re.search(r'Reproduction target.*?`(cargo test [^`]+)`',body)
    if target:
        manifest=re.search(r'--manifest-path (\S+)',target[1])[1]
        check(subprocess.run(["git","cat-file","-e",sh[1]+":"+manifest]).returncode==0,f"{n}: bad manifest")
        test=re.search(r'--test (\S+)',target[1])
        if test:
            testpath=(Path(manifest).parent/"tests"/(test[1]+".rs")).as_posix()
            check(subprocess.run(["git","cat-file","-e",sh[1]+":"+testpath]).returncode==0,f"{n}: bad test path")
files=sorted(p for p in Path("tasks").glob("*.md") if p.name not in {"VERIFY.md","README.md","TASKS.md","TASKS-BACKLOG.md","TASKS-COMPLETED.md","TASKS-EVIDENCE.md"})
cards={};dep={};statuses=Counter(); card_status={}
for f in files:
    parts=re.split(r'(?m)^<a id="([^"]+)"></a>\n### ([A-Z][A-Z0-9-]+) · ',read(f))
    for a,k,titlebody in zip(parts[1::3],parts[2::3],parts[3::3]):
        check(k not in cards and a==k.lower(),f"bad ID {k}")
        cards[k]=(f,titlebody);fields=["Block(s), priority, snapshot:","Depends on:","Deliver:","Outside scope:","Cases and expected evidence:","How to check:","Acceptance:","Actual:"]
        check(all(titlebody.count("**"+x+"**")==1 for x in fields),k+": missing field")
        d=re.search(r'\*\*Depends on:\*\* ([^\n]+)',titlebody)[1]
        dep[k]=re.findall(r'\[([A-Za-z0-9-]+)\]\(',d)
        st=re.search(r'(Ready · published|Available · not claimed|In progress · assigned|Blocked · prerequisites|Done · accepted)',titlebody)[1]
        card_status[k]=st
        statuses[st]+=1
        if st=="Done · accepted":
            check("**Actual:** Not run/Pending." not in titlebody and "**Actual:** Accepted" in titlebody and titlebody.count("[x]")==3,k+": missing acceptance evidence")
        else:
            check("**Actual:** Not run/Pending." in titlebody,k+": invented result")
        check(len(re.findall(r"^\| \["+re.escape(k)+r"\]\("+re.escape(f.relative_to("tasks").as_posix())+r"#"+re.escape(a)+r"\) \|",index,re.M))==1,k+": missing or duplicate unified index row")
        for manifest in re.findall(r'--manifest-path (rust-loader/[\w-]+/Cargo.toml)',titlebody):
            check(Path(manifest).is_file(),k+": missing manifest")
        for crate,target in re.findall(r'cargo test --manifest-path rust-loader/(ck-[\w-]+)/Cargo.toml --locked --offline --test ([\w-]+)',titlebody):
            path=Path("rust-loader")/crate/"tests"/(target+".rs")
            check(path.is_file() and "#[test]" in path.read_text(),k+": missing/empty baseline target")
known={"NCK-"+i for i in done}|{"R05"};seen=set()
accepted={k for k,st in card_status.items() if st=="Done · accepted"}
check(accepted=={"C01","C02","C03","C04","C05","C06","C07","C08","C10","C13","C14","C15","C16","C17","C18","C19","C20","C21","C22","C23","C24","C25","C26","C27","C28","C29","C30","C31","C32","C33","C34","R07B","R07D","R08"},"accepted roadmap card IDs")
for k,st in card_status.items():
    if st in {"Available · not claimed","In progress · assigned","Done · accepted","Ready · published"}:
        check(all(p in known or p in accepted for p in dep[k]),k+": marked eligible before dependencies")
    check(re.search(r"^\| \["+re.escape(k)+r"\]\([^\n]+ \| "+re.escape(st)+r" \|$",index,re.M),k+": status mismatch in index")
def visit(k,trail):
    check(k not in trail,"dependency cycle: "+str(trail+[k]))
    if k in seen or k in known:return
    check(k in cards,"missing dependency: "+k)
    for p in dep[k]:visit(p,trail+[k])
    seen.add(k)
for k in cards:visit(k,[])
check({k for k,st in card_status.items() if st=="In progress · assigned"}==set(),"in progress roadmap card IDs")
check(dep["C31"]==["C23","C24","C26","C27","C28","C29","C30"],"C31 typed scalar dependencies")
check(dep["C30"]==["C23","C24","C26","C27","C29"],"C30 EDID dependencies")
check(dep["C29"]==["C14","C28"],"C29 catalog dependencies")
check(dep["C28"]==["C25","C26","C27"],"C28 validation dependencies")
check(dep["C27"]==["C14","C21","C26"],"C27 recovery dependencies")
check(dep["C26"]==["C05","C22","C23","C24","C25"],"C26 save/reopen dependencies")
check(dep["C25"]==["C15","C18","C22","C23","C24"],"C25 reference dependencies")
check(dep["C24"]==["C18","C22","C23"],"C24 EDID dependencies")
check(dep["C23"]==["C05","C06","C20","C22"],"C23 EDID dependencies")
check(dep["C22"]==["C05","C06","C16","C17","C18","C19"],"C22 growth dependencies")
check(dep["C19"]==["C04","C05","C16","C17"],"C19 foundation dependencies")
check(len(cards)==384 and len(seen)==384,"unexpected card count at this baseline")
check({k for k,(f,body) in cards.items() if "Ready · published" in body}=={"R02","R03","R04","R06"},"published issue count")
for i in range(1,55):
    b=f"B{i:02d}"
    for s in ["E","R","I","A1","Q","U"]:check(b+"-"+s in cards,b+": missing implementation/evidence/UI responsibility")
    check(b+"-Q" in dep["PARITY"] and b+"-U" in dep["UI-END"],b+": absent from aggregate gate")
check("PARITY" in dep["M01"] and "M03" in dep["G00"] and "UI-END" in dep["X01"] and "X01" in dep["X01-GATE"] and "X01-GATE" in dep["X02"],"phase ordering")
positions=[]
for line in back.splitlines():
    if not line.startswith("| [") or "reverse.md#L" not in line:continue
    block=re.search(r'\[(\d\d) · ',line)[1]; ln=int(re.search(r'reverse.md#L(\d+)',line)[1]); src=git("show",base+":reverse.md").splitlines()[ln-1]
    check(src.startswith("| "+block+"."),block+": wrong native source row")
    mm=re.search(r'\bM([\d/–]+)',src.split("|")[1])
    if not mm:continue
    check(" | M"+mm[1]+" | " in line,block+": route mismatch")
    for part in mm[1].split("/"):
        n=[int(x) for x in part.split("–")];positions.extend(range(n[0],n[-1]+1))
check(sorted(positions)==list(range(1,214)),"menu coverage mismatch")
anchors={}
def doc_anchors(p):
    if p not in anchors:
        text=p.read_text(encoding="utf-8"); heads=re.findall(r'^#{1,6} (.*?)$',text,re.M)
        def slug(h):return re.sub(r'[^\w\- ]','',h.lower()).replace(" ","-")
        anchors[p]=set(re.findall(r'<a id="([^"]+)"',text))|{slug(h) for h in heads}
    return anchors[p]
for f in [Path("tasks/TASKS.md"),Path("tasks/TASKS-BACKLOG.md"),Path("tasks/TASKS-COMPLETED.md"),Path("tasks/TASKS-EVIDENCE.md"),*files]:
    for href in re.findall(r'\]\(([^\s)]+)\)',read(f)):
        u=urlparse(href)
        if u.scheme or u.netloc:continue
        p=((f.parent/unquote(u.path)) if u.path else f).resolve()
        check(p.is_file(),f"{f}: missing {href}")
        if u.fragment:check(unquote(u.fragment) in doc_anchors(p),f"{f}: missing #{u.fragment}")
old_queue=git("show",base+":TASKS.md")
for h in re.findall(r'^#{1,6} (.*?)$',old_queue,re.M):
    oldslug=re.sub(r'[^\w\- ]','',h.lower()).replace(" ","-")
    check(oldslug in doc_anchors(Path("tasks/TASKS.md").resolve()) and oldslug in doc_anchors(Path("TASKS.md").resolve()),"old public queue anchor removed: "+oldslug)
inbound=git("grep","-h","-o","-E",r"TASKS\.md#[a-zA-Z0-9_-]+",base,"--",":!TASKS.md")
for a in re.findall(r"TASKS\.md#([a-zA-Z0-9_-]+)",inbound):
    check(a in doc_anchors(Path("tasks/TASKS.md").resolve()) and a in doc_anchors(Path("TASKS.md").resolve()),"broken original inbound anchor: "+a)
print(f"PASS: {len(done)} completed, {len(cards)} roadmap cards ({len(accepted)} accepted), {len(seen)} DAG nodes, 54 blocks, {len(positions)} exclusive command positions, historical source ancestry, reproduction targets and internal links.")
print(dict(statuses))
```
