import json
import re
import subprocess
import sys
import time
from pathlib import Path

work = Path(r"C:\Users\Administrator\proof-logs\524")
repo = Path(r"C:\Users\Administrator\repos\rehearse524-wt")
open_fixture = work / "fixture-open" / "bir_data.db"
locked_fixture = work / "fixture-locked" / "bir_data.db"

runs = [
    ("row1-open", "windows-524-row1-inspect-suite.json", open_fixture, "copy", work / "row1-room-copy.db"),
    ("row2-locked", "windows-524-row2-locked-suite.json", locked_fixture, "once", None),
    ("row3-none", "windows-524-row3-none-suite.json", None, None, None),
    ("row4-door", "windows-524-row4-door-suite.json", locked_fixture, "owner", None),
]
results = []
wanted = set(sys.argv[1:])
selected = [row for row in runs if not wanted or row[0] in wanted]
for label, suite, source, mode, db_copy in selected:
    runner_log = work / f"{label}-runner.log"
    watch_log = work / f"{label}-watch.log"
    for path in (runner_log, watch_log):
        path.unlink(missing_ok=True)
    if db_copy is not None:
        db_copy.unlink(missing_ok=True)
    watcher = None
    if source is not None:
        watch_cmd = [sys.executable, str(work / "watch524.py"), str(source), mode, str(watch_log)]
        if db_copy is not None:
            watch_cmd.append(str(db_copy))
        watcher = subprocess.Popen(
            watch_cmd,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.STDOUT,
        )
    command = ["just", "e2e", "windows", str(work / suite), "--accounts", "mock"]
    started = time.time()
    with runner_log.open("wb") as handle:
        done = subprocess.run(command, cwd=repo, stdout=handle, stderr=subprocess.STDOUT)
    if watcher is not None:
        try:
            watcher.wait(timeout=5)
        except subprocess.TimeoutExpired:
            watcher.terminate()
            try:
                watcher.wait(timeout=5)
            except subprocess.TimeoutExpired:
                watcher.kill()
                watcher.wait()
    text = runner_log.read_text(encoding="utf-8", errors="ignore")
    match = re.search(r"Report: (.+?report\.md)", text)
    results.append({
        "label": label,
        "suite": suite,
        "mode": mode,
        "exit": done.returncode,
        "seconds": round(time.time() - started, 1),
        "report": match.group(1) if match else None,
        "runner_log": str(runner_log),
        "watch_log": str(watch_log),
    })
    print(f"{label}: exit={done.returncode}", flush=True)

summary = work / "run524once-summary.json"
summary.write_text(json.dumps(results, indent=1) + "\n", encoding="utf-8")
print(summary.read_text(), flush=True)
if any(row["exit"] for row in results):
    raise SystemExit(1)
