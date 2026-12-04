import json
from pathlib import Path
base = Path(r"C:\Users\Administrator\BuwizNsh\evidence\e2e")
items = [
    ("row1", base/"windows-20261204-123404"/"04-legacy524-open-inspect"/"relaunch-part-2-receipt.json"),
    ("row1r", base/"windows-20261204-123404"/"04-legacy524-open-inspect"/"relaunch-part-3-receipt.json"),
    ("row2", base/"windows-20261204-123505"/"04-legacy524-locked-add"/"relaunch-part-2-receipt.json"),
    ("row3", base/"windows-20261204-123550"/"04-legacy524-none"/"relaunch-part-2-receipt.json"),
    ("row4", base/"windows-20261204-123633"/"02-legacy524-door"/"relaunch-part-2-receipt.json"),
]
for name, path in items:
    x = json.load(open(path))
    print(name, [(s["id"], s.get("elapsed_ms"), s.get("ok")) for s in x["steps"]])
