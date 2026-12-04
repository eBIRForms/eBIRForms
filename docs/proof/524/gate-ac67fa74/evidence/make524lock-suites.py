import json
from pathlib import Path

d = Path(r"C:\Users\Administrator\proof-logs\524")
base = {
    "v": 1,
    "description": "#524 gate-ac67fa74 Windows migration lock-order proof. Mock loopback account, scratch data, no auth bypass, no live send.",
    "params": {
        "tin": "00012345300000",
        "name": "EXISTING ACCOUNT TAXPAYER",
        "address": "1 TEST ST",
        "zip": "1000",
        "rdo": "040",
        "start_option": "new-tp-start-opt-none",
        "pin": "2468",
        "owner_pin": "1357",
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

def key_resolve(close=False, minimize=False, lock=False):
    out = {"reopen_key": {"keybinding_chords": ["cmd-b", "ctrl-b"]}}
    if minimize:
        out["minimize_key"] = {"keybinding_chords": ["cmd-m", "ctrl-m"]}
    if lock:
        out["lock_key"] = {"keybinding_chords": ["cmd-l", "ctrl-l"]}
    return out

def proof(name, file, resolve):
    return {"name": name, "file": file, "required": False, "resolve": resolve}

def write(name, recipes):
    x = dict(base)
    x["recipes"] = recipes
    (d / name).write_text(json.dumps(x, indent=1) + "\n")

write("windows-524-row6-close-suite.json", [
    sign_in("sign-in-mock-fresh-pin.wants"), setup,
    proof("gate524-row6-close", "gate524-row6-close.json", key_resolve(close=True)),
])
write("windows-524-row6-minimize-suite.json", [
    sign_in("sign-in-mock-fresh-pin.wants"), setup,
    proof("gate524-row6-minimize", "gate524-row6-minimize.json", key_resolve(minimize=True)),
])
write("windows-524-row6-lockkey-suite.json", [
    sign_in("sign-in-mock-fresh-pin.wants"), setup,
    proof("gate524-row6-lockkey", "gate524-row6-lockkey.json", key_resolve(lock=True)),
])
write("windows-524-row7-close-suite.json", [
    sign_in("sign-in-mock-fresh-pin.wants"), setup, signup,
    proof("gate524-row7-close", "gate524-row7-close.json", key_resolve(close=True)),
])
print("wrote 4 lock-order suites")
