import json
from pathlib import Path

d = Path(r"C:\Users\Administrator\proof-logs\524")
base = {
    "v": 1,
    "description": "#524 gate-ac67fa74 Windows owner-lock proof harness. Mock loopback account, scratch data, no auth bypass, no live send.",
    "params": {
        "tin": "00012345300000",
        "name": "EXISTING ACCOUNT TAXPAYER",
        "address": "1 TEST ST",
        "zip": "1000",
        "rdo": "040",
        "start_option": "new-tp-start-opt-none",
        "pin": "2468",
        "owner_pin": "1357",
        "client_pin": "1357",
    },
}

def sign_in(file):
    return {"name": Path(file).stem, "file": file, "sign_in": True, "required": True, "accounts": "mock"}

setup = {"name": "setup-start", "file": "setup-start.wants", "required": True}
signup = {
    "name": "sign-up",
    "desktop": "sign-up.wants",
    "required": True,
    "resolve": {"tin_field": {"role": ["textbox", "textfield"], "name_regex": "^TIN, 9 digits", "before_first_use": True}},
}

def write(name, recipes):
    x = dict(base)
    x["recipes"] = recipes
    (d / name).write_text(json.dumps(x, indent=1) + "\n")

write("windows-524-gate-row1-door-suite.json", [
    sign_in("sign-in-mock-empty-b-pin.wants"),
    {"name": "gate524-door-closed", "file": "gate524-door-closed.json", "required": True},
])
write("windows-524-gate-row2-upgrade-suite.json", [
    sign_in("sign-in-mock-no-pin-a.wants"),
    {"name": "gate524-upgrade", "file": "gate524-upgrade.json", "required": True},
    sign_in("legacy-admin-sign-in.wants"),
])
write("windows-524-gate-row3-empty-suite.json", [
    sign_in("sign-in-mock-fresh-pin.wants"), setup,
    {"name": "gate524-empty-unlocked", "file": "gate524-empty-unlocked.json", "required": True},
])
write("windows-524-gate-row4-locked-suite.json", [
    sign_in("sign-in-mock-fresh-pin.wants"), setup, signup,
    {"name": "legacy524-locked-add", "file": "legacy524-locked-add.json", "required": True},
])
write("windows-524-gate-row4-none-suite.json", [
    sign_in("sign-in-mock-fresh-pin.wants"), setup, signup,
    {"name": "legacy524-none", "file": "legacy524-none.json", "required": True},
])
write("windows-524-gate-row5-open-suite.json", [
    sign_in("sign-in-mock-fresh-pin.wants"), setup, signup,
    {"name": "legacy524-open-inspect", "file": "legacy524-open-inspect.json", "required": True},
])
print("wrote 6 gate suites")
