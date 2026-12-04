import json
import re
import subprocess
import sys
import time
from pathlib import Path

work = Path(r"C:\Users\Administrator\proof-logs\524")
repo = Path(r"C:\Users\Administrator\repos\rehearse524-wt")
locked_fixture = work / "fixture-locked" / "bir_data.db"
runs = [
    ("row7-close", "windows-524-row7-close-suite.json", locked_fixture, "once"),
    ("row6a-close", "windows-524-row6-close-suite.json", locked_fixture, "owner"),
    ("row6b-minimize", "windows-524-row6-minimize-suite.json", locked_fixture, "owner"),
    ("row6c-lockkey", "windows-524-row6-lockkey-suite.json", locked_fixture, "owner"),
]
results=[]
wanted=set(sys.argv[1:])
for label,suite,source,mode in [r for r in runs if not wanted or r[0] in wanted]:
    runner_log=work/f"{label}-runner.log"; watch_log=work/f"{label}-watch.log"
    for p in (runner_log,watch_log): p.unlink(missing_ok=True)
    watcher=subprocess.Popen([sys.executable,str(work/'watch524.py'),str(source),mode,str(watch_log)],stdout=subprocess.DEVNULL,stderr=subprocess.STDOUT)
    xclick=None
    if 'close' in label or 'minimize' in label:
        helper = 'clickmin524.py' if 'minimize' in label else 'clickx524.py'
        xclick=subprocess.Popen([sys.executable,str(work/helper),str(watch_log)],stdout=subprocess.DEVNULL,stderr=subprocess.STDOUT)
    started=time.time()
    with runner_log.open('wb') as h:
        done=subprocess.run(['just','e2e','windows',str(work/suite),'--accounts','mock'],cwd=repo,stdout=h,stderr=subprocess.STDOUT)
    try: watcher.wait(timeout=5)
    except subprocess.TimeoutExpired: watcher.terminate()
    text=runner_log.read_text(errors='ignore')
    m=re.search(r'Report: (.+?report\.md)',text)
    row={'label':label,'exit':done.returncode,'seconds':round(time.time()-started,1),'report':m.group(1) if m else None,'runner_log':str(runner_log),'watch_log':str(watch_log)}
    results.append(row)
    print(f"{label}: exit={done.returncode}",flush=True)
    (work/'run524lock-summary.json').write_text(json.dumps(results,indent=1)+'\n')
if any(r['exit'] for r in results): raise SystemExit(1)
