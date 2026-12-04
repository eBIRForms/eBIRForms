import json
from pathlib import Path

d = Path(r"C:\Users\Administrator\proof-logs\524")
base_params = {
    "tin": "00012345300000",
    "name": "EXISTING ACCOUNT TAXPAYER",
    "address": "1 TEST ST",
    "zip": "1000",
    "rdo": "040",
    "start_option": "new-tp-start-opt-none",
    "pin": "2468",
}

def common(action_target, action_id, followup):
    steps = [
        {"id":"room-ready","op":"wait_until","target":"frame","timeout_ms":20000},
        {"id":"relaunch","op":"relaunch"},
        {"id":"owner-lock-first","op":"wait_until","target":"owner-lock-page","timeout_ms":20000,"screenshot":True},
        {"id":"owner-pin","op":"type","target":"owner-lock-pin","text":"$pin"},
        {"id":"offer-after-owner-pin","op":"wait_until","target":"migration-offer","timeout_ms":20000,"screenshot":True},
        {"id":"native-x-close-pause","op":"wait","timeout_ms":1000},
        {"id":"close-ask","op":"wait_until","target":"close-ask","timeout_ms":5000,"screenshot":True},
        {"id":"choose-hide","op":"click","target":"close-ask-hide"},
        {"id":"hidden-pause","op":"wait","timeout_ms":1000},
        {"id":"reopen","op":"keybinding","binding":"$reopen_key","scope":"focused","activate":True},
        {"id":"after-reopen-pause","op":"wait","timeout_ms":1000},
        {"id":"page-after-reopen","op":"assert","target":"shell","exists":True,"screenshot":True},
        {"id":action_id,"op":"click","target":action_target},
        {"id":"after-click-settle","op":"wait","timeout_ms":2000},
        {"id":"after-click-page","op":"assert","target":"shell","exists":True,"screenshot":True},
    ]
    if followup:
        steps += [
            {"id":"quit-and-relaunch","op":"relaunch"},
            {"id":"owner-lock-after-quit","op":"wait_until","target":"owner-lock-page","timeout_ms":20000,"screenshot":True},
            {"id":"owner-pin-again","op":"type","target":"owner-lock-pin","text":"$pin"},
            {"id":"home-after-owner-pin","op":"wait_until","target":"frame","timeout_ms":20000,"screenshot":True},
        ]
    steps.append({"id":"capture-final-tree","op":"assert","target":"proof-end-never","exists":True,"screenshot":True})
    return {
        "v": 1,
        "name": "gate524-" + action_id,
        "app": "bir-shell",
        "steps": steps,
        "params": ["pin", "reopen_key"],
    }

def suite(row, recipe):
    return {
        "v": 1,
        "description": "#524 row8 gate-ac67fa74 Windows unlocked-offer real-lock proof. Mock loopback account, scratch data, no auth bypass, no live send.",
        "params": base_params,
        "recipes": [
            {"name":"sign-in-mock-fresh-pin","file":"sign-in-mock-fresh-pin.wants","sign_in":True,"required":True,"accounts":"mock"},
            {"name":"setup-start","file":"setup-start.wants","required":True},
            {"name":"sign-up","desktop":"sign-up.wants","required":True,"resolve":{"tin_field":{"role":["textbox","textfield"],"name_regex":"^TIN, 9 digits","before_first_use":True}}},
            {"name":row,"file":recipe,"required":False,"resolve":{"reopen_key":{"keybinding_chords":["cmd-b","ctrl-b"]}}},
        ],
    }

rows = [
    ("row8-notnow", "migration-offer-not-now", False),
    ("row8-no", "migration-offer-no", False),
    ("row8-add", "migration-offer-add", True),
]
for row, target, followup in rows:
    rn = "gate524-" + row
    fn = rn + ".json"
    (d / fn).write_text(json.dumps(common(target, rn, followup), indent=1) + "\n")
    (d / ("windows-524-" + row + "-suite.json")).write_text(json.dumps(suite(rn, fn), indent=1) + "\n")
print("wrote row8 recipes and suites")
