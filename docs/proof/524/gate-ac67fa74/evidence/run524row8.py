import json
import re
import subprocess
import sys
import time
from pathlib import Path

work = Path(r"C:\Users\Administrator\proof-logs\524")
repo = Path(r"C:\Users\Administrator\repos\rehearse524-wt")
open_fixture = work / "fixture-open" / "bir_data.db"
runs = [
    ("row8-notnow", "windows-524-row8-notnow-suite.json"),
    ("row8-no", "windows-524-row8-no-suite.json"),
    ("row8-add", "windows-524-row8-add-suite.json"),
    ("row8-add-error", "windows-524-row8-add-error-suite.json"),
]
results = []
wanted = set(sys.argv[1:])
for label, suite in [r for r in runs if not wanted or r[0] in wanted]:
    runner_log = work / f"{label}-runner.log"
    watch_log = work / f"{label}-watch.log"
    for p in (runner_log, watch_log):
        p.unlink(missing_ok=True)
    watcher = subprocess.Popen([sys.executable, str(work / "watch524.py"), str(open_fixture), "once", str(watch_log)], stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)
    recipe_name = "gate524-" + label
    xclick = subprocess.Popen([sys.executable, str(work / "clickx-row8.py"), recipe_name], stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)
    started = time.time()
    with runner_log.open("wb") as h:
        done = subprocess.run(["just", "e2e", "windows", str(work / suite), "--accounts", "mock"], cwd=repo, stdout=h, stderr=subprocess.STDOUT)
    for proc in (watcher, xclick):
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.terminate()
    text = runner_log.read_text(errors="ignore")
    m = re.search(r"Report: (.+?report\.md)", text)
    row = {"label": label, "exit": done.returncode, "seconds": round(time.time() - started, 1), "report": m.group(1) if m else None}
    results.append(row)
    print(f"{label}: exit={done.returncode}", flush=True)
    (work / "run524row8-summary.json").write_text(json.dumps(results, indent=1) + "\n")
if any(r["exit"] for r in results):
    raise SystemExit(1)
