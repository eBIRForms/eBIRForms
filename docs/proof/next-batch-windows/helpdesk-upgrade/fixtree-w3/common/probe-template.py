import json, os, subprocess, sys
from pathlib import Path
ROOT=Path(r'C:\fixtree-w3-proof\ROUND')
CLI=r'C:\Users\Administrator\.cargo\bin\gpui-agent.exe'
ADDR='127.0.0.1:17421'
def env():
 e=dict(os.environ); e['GPUI_AGENT_TOKEN']='change-me-e2e-token'; e['GPUI_AGENT_ADDR']=ADDR; return e
def capture(label):
 subprocess.run([r'C:\Program Files\PowerShell\7\pwsh.exe','-NoProfile','-File',str(ROOT/'capture-desktop.ps1'),'-Path',str(ROOT/f'{label}-desktop.png')],capture_output=True,timeout=20)
def snapshot(label):
 cp=subprocess.run([CLI,'--addr',ADDR,'snapshot'],env=env(),capture_output=True,text=True,timeout=30)
 (ROOT/f'{label}-snapshot.json').write_text(cp.stdout,encoding='utf-8')
 def walk(x,lines):
  if isinstance(x,dict):
   parts=[]
   for k in ('id','role','name','label','value','text','accessibilityLabel'):
    v=x.get(k)
    if v not in (None,''): parts.append(f'{k}={v}')
   if parts: lines.append(' | '.join(parts))
   for v in x.values(): walk(v,lines)
  elif isinstance(x,list):
   for v in x: walk(v,lines)
 try: data=json.loads(cp.stdout)
 except Exception: data=[]
 lines=[]; walk(data,lines); (ROOT/f'{label}-nodes.txt').write_text('\n'.join(lines),encoding='utf-8')
def run(label,recipe):
 outdir=ROOT/f'{label}-shots'; outdir.mkdir(exist_ok=True)
 cmd=[CLI,'--addr',ADDR,'recipe','--schema',r'C:\Users\Administrator\repos\eBIRForms-fixtree\agent-recipes\bir.schema.json','run',str(ROOT/recipe),'--receipt-out',str(ROOT/f'{label}-receipt.json'),'--screenshot-dir',str(outdir),'--screenshot-flagged','--yes']
 cp=subprocess.run(cmd,env=env(),capture_output=True,text=True,timeout=90)
 (ROOT/f'{label}-stdout.json').write_text(cp.stdout,encoding='utf-8'); (ROOT/f'{label}-stderr.txt').write_text(cp.stderr,encoding='utf-8')
 capture(label); snapshot(label); print(label,'exit',cp.returncode)
if __name__=='__main__':
 if sys.argv[1]=='snapshot': capture(sys.argv[2]); snapshot(sys.argv[2])
 else: run(sys.argv[1],sys.argv[2])
