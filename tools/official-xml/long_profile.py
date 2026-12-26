"""What BIR's own pages file for a tax profile with a long or a comma name, a
long address or a long line of business: plays each form's sample steps in runtime.js, lets the page load a
made-up profile (loadBGXML) and prints the boxes that differ from a short one.
jsdom, not mshta: never evidence for tests/mshta-oracle.

    npm ci
    python3 tools/official-xml/long_profile.py /path/to/buwiz-validation \\
      > crates/bir-app-api/src/screen_form_module/tests/fixtures/long_profile.jsdom.json
"""
import json,os,re,subprocess,sys,tempfile
from urllib.parse import quote
from concurrent.futures import ThreadPoolExecutor
T=os.path.dirname(os.path.abspath(__file__)); L=os.path.join(T,"..","..")
P=os.path.join(sys.argv[1],"package/forms/"); O=tempfile.mkdtemp()
S=L+"/crates/bir-core/tests/sample-payloads/"
forms=[l.split() for l in open(T+"/forms.txt") if l.strip()]

def esc(t): return quote(t.encode("latin-1"),safe="@*_+-./")
BASE="UNIT 1204 SAMPLE TOWER, 88 SAMPLE AVENUE CORNER EXAMPLE STREET, BARANGAY SAN EXAMPLE, SAMPLE VILLAGE PHASE 2, QUEZON CITY, METRO MANILA, PHILIPPINES, NEAR THE EXAMPLE PUBLIC MARKET AND THE SAMPLE CHURCH, SECOND FLOOR LEFT WING, REAR ENTRANCE, GATE 3 OF THE EXAMPLE COMPOUND, ACROSS SAMPLE PLAZA, LOT 7 BLOCK 12, EXAMPLE EXTENSION ROAD"
NAME="SAMPLE EXAMPLE TRADING AND GENERAL MERCHANDISE CORPORATION OF THE PHILIPPINES, INCORPORATED, FORMERLY EXAMPLE SAMPLE BROTHERS AND SISTERS ENTERPRISES AND SERVICES COMPANY LIMITED, DOING BUSINESS UNDER THE NAME AND STYLE OF SAMPLE STORES"
def inside(a,cut):
    e=esc(a); return len(e)>cut and (e[cut-1]=="%" or e[cut-2]=="%")
def pick(cut,want,n=140):
    for pad in range(0,60):
        a=("9"*(pad%7+1)+" ")*(pad//7+1)+BASE; a=a[:n]
        if a[-1]!=" " and inside(a,cut)==want and a[-1]!=",": return a
short="123 SAMPLE STREET, QUEZON CITY"
C={"base":("SAMPLE DUMMY TAXPAYER",short),
 "a70":("SAMPLE DUMMY TAXPAYER",BASE[:69]+"X"),"a90":("SAMPLE DUMMY TAXPAYER",BASE[:89]+"X"),"a110":("SAMPLE DUMMY TAXPAYER",BASE[:109]+"X"),
 "a140clean100":("SAMPLE DUMMY TAXPAYER",pick(100,False)),"a140inside100":("SAMPLE DUMMY TAXPAYER",pick(100,True)),
 "a140clean127":("SAMPLE DUMMY TAXPAYER",pick(127,False)),"a140inside127":("SAMPLE DUMMY TAXPAYER",pick(127,True)),
 "n120":(NAME[:119]+"X",short),"long":(NAME[:229]+"X",BASE[:299]+"X"),
 "comma":("DELA CRUZ, JUAN SANTOS, JR.",short),"nocomma":("JUAN SANTOS DELA CRUZ",short),
 "n61":(NAME[:60]+"X",short),"lob200":("SAMPLE DUMMY TAXPAYER",short),"a200":("SAMPLE DUMMY TAXPAYER",BASE[:199]+"X"),
 "latin":("PEÑA & NIÑO SAMPLE'S CO.",("PEÑAFRANCIA & NIÑO STREET #5, "+BASE)[:140])}
LOB={"lob200":NAME[:199]+"X"}
MANY="0619e 0619f 1600pt 1600vt 1601c 1601eq 1601fq 1603q 1604e 1700 1701 1701a 1701q 1702ex 1702rt 1707 1800 2000 2000ot 2200c 2200m 2200p 2552".split()
words=BASE.split(" ")
for i,n in enumerate(range(40,201,8)):
    w=words[i%9:]+words[:i%9]; a=" ".join(w)[:n]
    if a[-1] in " ,": a=a[:-1]+"X"
    C["len%d"%n]=("SAMPLE DUMMY TAXPAYER",a)
C["latin"]=(C["latin"][0],C["latin"][1].rstrip())
assert all(v[1] for v in C.values())
os.makedirs(O+"/out2"); os.makedirs(O+"/profile")
def one(f,case):
    fid,h=f; code=fid.split("-v")[0]; hta=P+"BIR-Form"+h+".hta"
    src=open(hta,encoding="latin-1").read()
    t=[x for x in re.findall(r"formTypeVal\[1\]\s*==\s*['\"]([^'\"]+)",src)]
    ft=h if h in t else (t[0] if t else h)
    st=sorted(x for x in os.listdir(S) if x.lower().startswith(code.lower()+"-") and x.endswith(".steps.json"))
    name,addr=C[case]; prof=O+"/profile/%s.%s.xml"%(fid,case)
    kv=[("fn",esc(name)),("tin1","123"),("tin2","456"),("tin3","788"),("tin4","00000"),("rdo","039"),("lob",esc(LOB.get(case,"SAMPLE CONSULTING SERVICES"))),("regAddr",esc(addr)),("zip","1100"),("telNo","09170000000"),("email","sample@example.com"),("formType",ft)]
    open(prof,"w").write("<?xml version='1.0'?>\n"+"".join("<div>%s=%s%s=</div>\n"%(k,v,k) for k,v in kv))
    pre=[] if code=="1702RT" or code=="1702rt" else json.load(open(S+st[0]))
    if code.lower()=="1702ex":
        # mshta runs the page in quirks mode, where getElementById also finds a name.
        pre=[{"call":"(function(){var f=document.getElementById.bind(document);document.getElementById=function(i){return f(i)||document.getElementsByName(i)[0]||null}})()"}]+pre
    if code.lower()=="1701ms":
        # its RDO list comes from a file jsdom does not load; the loader stops without the box
        pre=pre+[{"call":"(function(){if(!document.getElementById('frm1701MS:txtRDOCode')){var e=document.createElement('input');e.type='hidden';e.id='frm1701MS:txtRDOCode';document.body.appendChild(e)}})()"}]
    steps=pre+[{"call":"loadBGXML(%s)"%json.dumps(prof)},{"wait":200}]
    if code=="1801":
        # the page copies the profile into a new return after it has read it
        a=src.index("// New form. Populate fields"); b=src.index("// add default iterating fields",a)
        steps.append({"call":re.sub(r"//.*","",src[a:b]).replace("\n"," ").replace("\r"," ")})
    sp=O+"/out2/%s.%s.steps.json"%(fid,case); json.dump(steps,open(sp,"w"))
    xp=O+"/out2/%s.%s.xml"%(fid,case); err=""
    out=""
    try:
        r=subprocess.run(["node",T+"/runtime.js",hta,sp],capture_output=True,timeout=120)
        out=r.stdout.decode("utf-8","replace"); err=r.stderr.decode()[-200:]
    except subprocess.TimeoutExpired: err="TIMEOUT"
    if out: open(xp,"w",newline="").write(out)
    return fid,case,re.findall(r"<div>([^=<>]+)=(.*?)\1=</div>",out,re.S),err if not out else ""
def main():
    jobs=[(f,c) for f in forms for c in C if not c.startswith("len") or f[0].split("-v")[0] in MANY]; res={}
    with ThreadPoolExecutor(4) as e:
        for fid,case,kv,err in e.map(lambda j:one(*j),jobs):
            res.setdefault(fid,{})[case]=kv
            if err: print(fid,case,"ERR",err,file=sys.stderr)
    out={}
    for fid,cs in res.items():
        base=cs["base"]; o={}
        if not base: sys.exit(fid+": the page filed nothing")
        for case,kv in cs.items():
            if case=="base": continue
            if not kv: continue
            d={}
            for i,(k,v) in enumerate(kv):
                if i>=len(base) or base[i]!=(k,v): d[k]=v
            o[case]=d
        out[fid]=o
    print(json.dumps({"cases":{k:{"name":v[0],"address":v[1],"line_of_business":LOB.get(k,"SAMPLE CONSULTING SERVICES")} for k,v in C.items()},"forms":out},ensure_ascii=False,indent=0))
main()
