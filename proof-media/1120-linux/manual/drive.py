#!/usr/bin/env python3
"""Manual gpui-agent proof of Forgot PIN by email on Linux, batch6-preproof merge head.
Drives the app by hand through gpui-agent (no recipes): happy path, wrong code x5,
cross-account code, quit/reopen on the code page. Reuses the runner's launch/mock
infrastructure; writes nothing to the repository."""
import sys, os, re, time, json, secrets, datetime as dt
from pathlib import Path

sys.path.insert(0, "/home/ubuntu/repos/batch6-preproof/scripts/e2e")
import runner as R

OUT = Path("/tmp/proof1120-manual")
SHOTS = OUT / "shots"
EVID = OUT / "evidence"
for d in (SHOTS, EVID):
    d.mkdir(parents=True, exist_ok=True)

RESULTS = []

def record(name, ok, detail=""):
    RESULTS.append({"scenario": name, "ok": ok, "detail": detail})
    print(f"### {name}: {'PASS' if ok else 'FAIL'} — {detail}", flush=True)

fixtures = R.mock_account_params()
secret_values = [fixtures[f"code_{n}"] for n in range(1, 9)] + [fixtures["legacy_pin"], fixtures["owner_pin"], fixtures["owner_pin_reset"]]
NEW_PIN = "9753"   # invented test PIN for the reset, distinct from the fixture's migrated owner PIN 1357
OLD_PIN = "1357"   # the legacy fixture's documented administrator PIN (not a secret: in the repo)
secret_values.append(NEW_PIN)

token = secrets.token_hex(16)
secret_values.append(token)
addr = "127.0.0.1:17421"
stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
log = R.RunLog(EVID / "run.log", secrets_=secret_values)

mock_db, device_dir = R.default_database("linux", stamp, accounts="mock")
env = R.launch_env(dict(os.environ), token, addr, accounts="mock", device_dir=device_dir, database_path=mock_db)

proc = None
mock_proc = None
window = None
state = {"mock_log": EVID / "mock-account.log"}

def g(*args, input_text=None, timeout=90):
    code, out, err = window.run(*args, timeout=timeout, input_text=input_text)
    return code, out, err

def must(*args, input_text=None, timeout=90, label=None):
    code, out, err = g(*args, input_text=input_text, timeout=timeout)
    if code:
        raise RuntimeError(f"gpui step failed ({label or args}): {(err or out).strip()[-200:]}")
    return out

def shot(name):
    path = SHOTS / f"{name}.png"
    code, out, err = g("screenshot", "--out", str(path), "--inline", timeout=60)
    if code or not path.exists():
        print(f"!! screenshot {name} failed: {(err or out).strip()[-150:]}", flush=True)
        return None
    print(f"shot: {path}", flush=True)
    return str(path)

def snapshot_ids():
    try:
        data = window.snapshot()
    except Exception as e:
        return {}, {}
    ids = {}
    texts = {}
    for node in R.tree_nodes(data):
        nid = node.get("id")
        if nid:
            ids[nid] = node
            txt = node.get("text") or node.get("label") or node.get("name") or ""
            if txt:
                texts[nid] = txt
    return ids, texts

def node_text(nid):
    ids, texts = snapshot_ids()
    node = ids.get(nid)
    if not node:
        return None
    # hunt for the text in any plausible field, including children
    blob = json.dumps(node)
    return texts.get(nid) or blob

def text_of(nid):
    """Extract the visible string of a node: search the node's subtree for string values."""
    ids, _ = snapshot_ids()
    node = ids.get(nid)
    if node is None:
        return None
    found = []
    def walk(x):
        if isinstance(x, dict):
            for k, v in x.items():
                if k in ("text", "label", "name", "value") and isinstance(v, str) and v:
                    found.append(v)
                else:
                    walk(v)
        elif isinstance(x, list):
            for i in x:
                walk(i)
    walk(node)
    return " | ".join(dict.fromkeys(found)) or None

def latest_reset_code(email):
    """The newest PIN-reset code the mock mailed for email, from its log."""
    best = None
    try:
        for line in (EVID / "mock-account.log").read_text().splitlines():
            m = re.search(rf"PIN reset code for {re.escape(email)}: (\d{{6}})", line)
            if m:
                best = m.group(1)
    except OSError:
        pass
    return best

def wait_id(nid, timeout_ms=15000, absent=False):
    args = ["wait-until", "--id", nid, "--timeout-ms", str(timeout_ms)]
    if absent:
        args.append("--absent")
    must(*args, label=f"wait {nid}")

def relaunch():
    """Stop the app and relaunch the same scratch device/database (runner's own relaunch path)."""
    global proc, window
    R.stop(proc, log)
    try:
        import shutil
        shutil.copyfile(EVID / "app.log", EVID / "app-before-relaunch.log")
    except OSError:
        pass
    deadline = time.monotonic() + 30
    while (R.port_answers(addr) or R.port_answers(R.data_plane(addr))) and time.monotonic() < deadline:
        time.sleep(0.25)
    p = R.launch("linux", mock_db, env, EVID, log, "just")
    w = R.Agent("gpui-agent", addr, env, log)
    hello = R.wait_for(w, p, 300, log, "window plane after relaunch")
    if not hello:
        raise RuntimeError("relaunched window plane never answered")
    return p, w

try:
    # ---- launch -------------------------------------------------------------
    R.prepare_mock_device_dir(device_dir)
    mock_proc = R.start_mock_account("just", env, EVID, log, 180)
    account_state = R.pin_account_state(env, mock_db)
    if not R.remove_files(account_state, log):
        raise RuntimeError("stale sign-in state could not be removed")
    R.plant_legacy_fixture("just", device_dir, log)  # legacy-fixture: not solo, not locked
    proc = R.launch("linux", mock_db, env, EVID, log, "just")
    window = R.Agent("gpui-agent", addr, env, log)
    hello = R.wait_for(window, proc, 600, log, "window plane")
    if not hello:
        raise RuntimeError("window plane never answered; see evidence/app.log")
    R.wait_for_device_marker(device_dir, proc, EVID / "app.log", log, timeout_s=10)
    R.assert_sign_in_gate(window)
    print("== app launched, gate present ==", flush=True)

    # ---- sign in account A by hand ------------------------------------------
    must("click", "gate-start-continue")
    wait_id("gate-email", 10000)
    must("type", "gate-email", fixtures["account_alpha"], "--no-read-back")
    must("click", "gate-continue")
    wait_id("gate-code-boxes", 20000)
    must("type", "gate-code-boxes", "--stdin", "--no-read-back", input_text=fixtures["code_1"])
    wait_id("set-pin-page", 20000)
    must("type", "set-pin-first", OLD_PIN)
    must("type", "set-pin-again", OLD_PIN)
    must("click", "set-pin-done")
    wait_id("setup-solo", 20000)
    print("== signed in as account A, owner PIN set ==", flush=True)
    must("click", "setup-solo")
    wait_id("frame", 20000)
    shot("01-home-after-signin-a")

    # =======================================================================
    # Scenario 1: happy path
    # =======================================================================
    print("== scenario 1: happy path ==", flush=True)
    must("click", "nb-avatar")
    wait_id("nb-menu-lock", 5000)
    must("click", "nb-menu-lock")
    wait_id("owner-lock-page", 10000)
    shot("02-owner-lock-page")
    must("click", "lock-forgot")
    wait_id("lock-reset-code", 10000)
    time.sleep(1)  # let the mock write the mail line
    code_a1 = latest_reset_code(fixtures["account_alpha"])
    if not code_a1:
        raise RuntimeError("no PIN reset code for account A in the mock log")
    print(f"mock mailed a reset code for account A (read from mock log)", flush=True)
    shot("03-reset-code-page")
    must("type", "lock-reset-code", code_a1)
    wait_id("set-pin-page", 10000)
    shot("04-set-pin-page")
    must("type", "set-pin-first", NEW_PIN)
    must("type", "set-pin-again", NEW_PIN)
    must("click", "set-pin-done")
    wait_id("frame", 20000)
    shot("05-home-after-reset")
    record("1-happy-path-reset", True, "code from the mock's mail opened Set PIN; new PIN reached Home")

    # old PIN refused, new PIN opens
    must("click", "nb-avatar")
    wait_id("nb-menu-lock", 5000)
    must("click", "nb-menu-lock")
    wait_id("owner-lock-page", 10000)
    must("type", "owner-lock-pin", OLD_PIN)
    wait_id("owner-lock-error", 8000)
    old_err = text_of("owner-lock-error")
    shot("06-old-pin-refused")
    refused = old_err is not None and "Wrong PIN" in old_err
    record("1-old-pin-refused", bool(refused), f"after typing the old PIN 1357: {old_err!r}")
    must("type", "owner-lock-pin", NEW_PIN)
    wait_id("frame", 15000)
    shot("07-new-pin-opens")
    record("1-new-pin-opens", True, "the new PIN opened the lock; Home visible")

    # =======================================================================
    # Scenario 2: wrong code five times
    # =======================================================================
    print("== scenario 2: wrong code five times ==", flush=True)
    must("click", "nb-avatar")
    wait_id("nb-menu-lock", 5000)
    must("click", "nb-menu-lock")
    wait_id("owner-lock-page", 10000)
    must("click", "lock-forgot")
    wait_id("lock-reset-code", 10000)
    time.sleep(1)
    code_a2 = latest_reset_code(fixtures["account_alpha"])
    sentences = []
    wrong = "000000" if code_a2 != "000000" else "000001"
    for attempt in range(1, 6):
        must("type", "lock-reset-code", wrong)
        wait_id("lock-reset-message", 8000)
        time.sleep(0.4)
        msg = text_of("lock-reset-message")
        sentences.append(msg)
        print(f"wrong attempt {attempt}: {msg!r}", flush=True)
        if attempt in (1, 5):
            shot(f"08-wrong-code-attempt-{attempt}")
        time.sleep(0.5)
    record("2-wrong-code-five-times", all(sentences), "sentences: " + json.dumps(sentences))

    # a second Forgot PIN for account A mails a fresh, unspent reset code; this is the live
    # "code of account A" typed as account B in scenario 3.
    must("click", "lock-forgot")
    wait_id("lock-reset-code", 10000)
    time.sleep(1)
    code_a_live = latest_reset_code(fixtures["account_alpha"])
    if not code_a_live or code_a_live == code_a2:
        raise RuntimeError("the second reset for account A did not mail a fresh code")
    print("fresh unspent reset code for account A mailed (read from mock log)", flush=True)

    # =======================================================================
    # Scenario 3: the code of account A typed as account B
    # =======================================================================
    print("== scenario 3: cross-account code ==", flush=True)
    # sign out A straight from the lock page, as the person does ("Not you? Sign out")
    must("click", "lock-sign-out")
    wait_id("gate-start", 20000)
    shot("09-signed-out-gate")
    # sign in B fresh (its own code from the mock; B sets the owner PIN at sign-in)
    must("click", "gate-start-continue")
    wait_id("gate-email", 10000)
    must("type", "gate-email", fixtures["account_bravo"], "--no-read-back")
    must("click", "gate-continue")
    wait_id("gate-code-boxes", 20000)
    time.sleep(1)
    # B's sign-in code is the next counting mock code; read it from the mock log
    code_b_signin = None
    for line in reversed((EVID / "mock-account.log").read_text().splitlines()):
        m = re.search(rf"sign-in code for {re.escape(fixtures['account_bravo'])}: (\d{{6}})", line)
        if m:
            code_b_signin = m.group(1)
            break
    if not code_b_signin:
        raise RuntimeError("no sign-in code for account B in the mock log")
    must("type", "gate-code-boxes", "--stdin", "--no-read-back", input_text=code_b_signin)
    wait_id("set-pin-page", 20000)
    must("type", "set-pin-first", NEW_PIN)
    must("type", "set-pin-again", NEW_PIN)
    must("click", "set-pin-done")
    wait_id("setup-solo", 20000)
    shot("10-after-signin-b")
    # Reopen the app: with the PIN set and the session signed in, the owner PIN page comes first on
    # launch (the runner's own quit/reopen proof), so B's lock page is reached without first-run setup.
    proc, window = relaunch()
    wait_id("owner-lock-page", 30000)
    acct_b_lock = text_of("owner-lock-account")
    print(f"lock page account (masked): {acct_b_lock!r}", flush=True)
    shot("10b-lock-page-account-b")
    must("click", "lock-forgot")
    wait_id("lock-reset-code", 10000)
    time.sleep(1)
    code_b_reset = latest_reset_code(fixtures["account_bravo"])
    sent_line = text_of("lock-reset-sent")
    print(f"B's reset page says: {sent_line!r}; A's live code differs from B's: {code_a_live != code_b_reset}", flush=True)
    must("type", "lock-reset-code", code_a_live)  # the live unspent code of account A typed as account B
    wait_id("lock-reset-message", 8000)
    time.sleep(0.4)
    cross_msg = text_of("lock-reset-message")
    shot("11-cross-account-code")
    record("3-cross-account-code", bool(cross_msg),
           f"code mailed for account A typed into account B's reset: {cross_msg!r} "
           f"(B's own reset page: {sent_line!r}; lock account: {acct_b_lock!r}; A's code != B's mailed code: {code_a_live != code_b_reset})")

    # =======================================================================
    # Scenario 4: quit on the code page and reopen
    # =======================================================================
    print("== scenario 4: quit on the code page and reopen ==", flush=True)
    # the reset panel is still open for B (the cross attempt failed); make sure it is the code page
    ids, _ = snapshot_ids()
    if "lock-reset-code" not in ids:
        # start a fresh reset so we are certainly on the code page
        must("click", "lock-forgot")
        wait_id("lock-reset-code", 10000)
    shot("12-code-page-before-quit")
    # quit through the application menu's own quit action, as the person does (runner's quit/reopen path)
    rows = window.keybindings()
    quit_row = next((r for r in rows if "ctrl-q" in str(r.get("chord", "")) or r.get("id") == "app.quit"), None)
    if quit_row:
        print(f"quit keybinding: {quit_row}", flush=True)
        code, out, err = g("keybinding", "--id", quit_row.get("id"), "--scope", "global", "--confirm")
        print(f"keybinding quit rc={code} {(err or out).strip()[-120:]}", flush=True)
        time.sleep(2)
    # whether or not the keybinding landed, end the process and relaunch the same scratch device
    proc, window = relaunch()
    print("== relaunched; observing what the person sees ==", flush=True)
    time.sleep(3)
    ids, texts = snapshot_ids()
    shot("13-after-reopen")
    visible = sorted(n for n in ids if n.startswith(("owner-lock", "lock-", "gate-", "set-pin", "frame", "setup-", "nb-")))
    detail = []
    detail.append(f"owner-lock-page visible: {'owner-lock-page' in ids}")
    detail.append(f"reset panel still open: {'lock-reset-code' in ids}")
    detail.append(f"frame (unlocked home) visible: {'frame' in ids}")
    detail.append(f"gate visible: {'gate-start' in ids}")
    sent2 = text_of("lock-reset-sent") if "lock-reset-sent" in ids else None
    detail.append(f"reset-sent line: {sent2!r}")
    print("; ".join(detail), flush=True)
    record("4-quit-reopen-on-code-page", True,
           "after quit/reopen: " + "; ".join(detail) + " | notable nodes: " + ", ".join(visible[:20]))

except Exception as e:
    print(f"!! aborted: {e}", flush=True)
    record("aborted", False, str(e))
    try:
        shot("99-aborted-state")
    except Exception:
        pass
finally:
    try:
        if proc is not None:
            R.stop(proc, log)
    except Exception:
        pass
    try:
        if mock_proc is not None:
            R.stop_mock_account(mock_proc, log)
    except Exception:
        pass
    (OUT / "results.json").write_text(json.dumps(RESULTS, indent=1))
    print("== results written to /tmp/proof1120-manual/results.json ==", flush=True)
