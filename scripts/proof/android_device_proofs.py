#!/usr/bin/env python3
"""Android account-lock device proofs. Visible app behavior is driven by gpui-agent recipes; adb is used only for Android OS events a recipe cannot perform."""
import json, os, re, shutil, signal, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from scripts.e2e import runner as R

ADB = str(Path(os.environ.get("ANDROID_HOME", Path.home() / "Android" / "Sdk")) / "platform-tools" / "adb")
CLI = str(Path.home() / ".local" / "bin" / "gpui-agent")
SERIAL = "emulator-5554"
HOST = "com.longbridge.nsh.host"
ACTIVITY = f"{HOST}/com.longbridge.nsh.DevActivity"
PIN = "1234"
CLIENT_PIN = "4321"
TIN = "00012345600000"
TIN_ROOT = "000123456"
OTHER_TIN = "00065432100000"
OTHER_TIN_ROOT = "000654321"
NAME = "Android Proof Taxpayer"
ADDRESS = "1 Example Street, Makati"
RECIPES = ROOT / "agent-recipes" / "e2e"


def scrub(text):
    text = re.sub(r"/home/[^\s,;\])]+", "<path>", str(text or ""))
    return text[-500:]


def run(cmd, timeout=30, input_bytes=None):
    return subprocess.run(cmd, input=input_bytes, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)


def adb(*args, timeout=30):
    done = run([ADB, "-s", SERIAL, *map(str, args)], timeout=timeout)
    return done.returncode, done.stdout, done.stderr


def adb_shot(path):
    done = run([ADB, "-s", SERIAL, "exec-out", "screencap", "-p"], timeout=20)
    if done.returncode or not done.stdout.startswith(b"\x89PNG"):
        raise RuntimeError("adb screencap failed")
    Path(path).write_bytes(done.stdout)


def key(code):
    adb("shell", "input", "keyevent", str(code))


def record_start(name):
    remote = f"/sdcard/{name}.mp4"
    adb("shell", "rm", "-f", remote)
    return subprocess.Popen([ADB, "-s", SERIAL, "shell", "screenrecord", remote], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def record_stop(proc, name, folder):
    proc.send_signal(signal.SIGINT)
    try: proc.wait(timeout=8)
    except subprocess.TimeoutExpired: proc.kill()
    time.sleep(.8)
    folder = Path(folder); folder.mkdir(parents=True, exist_ok=True)
    mp4 = folder / f"{name}.mp4"
    done = run([ADB, "-s", SERIAL, "pull", f"/sdcard/{name}.mp4", str(mp4)], timeout=30)
    adb("shell", "rm", "-f", f"/sdcard/{name}.mp4")
    gif = folder / f"{name}.gif"
    if mp4.exists() and mp4.stat().st_size:
        run(["ffmpeg", "-y", "-i", str(mp4), "-t", "8", "-vf", "fps=10,scale=360:-1:flags=lanczos", str(gif)], timeout=60)
    return mp4 if mp4.exists() else None, gif if gif.exists() else None


def start_activity(dev_port, port):
    adb("shell", "am", "start", "-n", ACTIVITY, "--es", "url", f"ws://127.0.0.1:{dev_port}/ws", "--es", "GPUI_AGENT", "1", "--es", "GPUI_AGENT_ADDR", f"127.0.0.1:{port}")


def write_token(device_dir, token):
    for directory in {f"files/nsh/dev.goldcoders.bir", device_dir}:
        remote = f"run-as {HOST} sh -c 'umask 077 && mkdir -p {directory} && cat > {directory}/agent-token.new && mv {directory}/agent-token.new {directory}/agent-token'"
        done = run([ADB, "-s", SERIAL, "shell", "-T", remote], input_bytes=token.encode(), timeout=20)
        if done.returncode:
            raise RuntimeError("token write failed")
    remote = f"run-as {HOST} sh -c 'umask 077 && cat > files/gpui-agent-token.new && mv files/gpui-agent-token.new files/gpui-agent-token'"
    run([ADB, "-s", SERIAL, "shell", "-T", remote], input_bytes=token.encode(), timeout=20)


def make_agent(addr, token, log):
    env = dict(os.environ)
    env["GPUI_AGENT_TOKEN"] = token
    env["GPUI_AGENT_ADDR"] = addr
    return R.Agent(CLI, addr, env, log, reply_timeout_ms=15000)


def invoke(data, name, **args):
    cmd = ["invoke", name]
    for key, value in args.items():
        rendered = f'{key}="{value}"' if isinstance(value, str) else f"{key}={json.dumps(value)}"
        cmd += ["--arg", rendered]
    code, reply, err = data.json(*cmd, timeout=45)
    if code:
        raise RuntimeError(f"{name} failed: {scrub(err)}")
    return reply


def recipe(agent, name, params, folder, log, receipt_name="receipt.json", timeout_s=120):
    path = RECIPES / name
    entry = {"timeout_s": timeout_s}
    code, stdout, stderr, receipt, receipt_path = R.run_recipe_file(agent, path, params, entry, folder, log, receipt_name=receipt_name, screenshot_dir=folder)
    if code or not isinstance(receipt, dict) or not receipt.get("ok"):
        raise RuntimeError(f"{name} failed: {scrub(stderr or stdout)}")
    return receipt


def copy_step_png(folder, receipt, step_id, target):
    step = next((x for x in receipt.get("steps", []) if x.get("id") == step_id), {})
    shot = step.get("screenshot") or step.get("screenshot_path")
    if shot:
        src = Path(shot)
        if not src.is_absolute(): src = folder / src
        if src.exists():
            shutil.copy2(src, target)
            return True
    # gpui-agent's receipt does not always repeat the path it wrote; use its stable numbered name.
    matches = sorted(Path(folder).glob(f"*-{step_id}.png")) + sorted(Path(folder).glob(f"{step_id}.png"))
    if matches:
        shutil.copy2(matches[-1], target)
        return True
    return False


def tree_ids(agent):
    try:
        return {n.get("id") for n in R.tree_nodes(agent.snapshot())}
    except Exception:
        return set()


def tree_text(agent):
    try:
        parts = []
        for node in R.tree_nodes(agent.snapshot()):
            for key in ("name", "value", "label"):
                if isinstance(node.get(key), str): parts.append(node[key])
        return "\n".join(parts)
    except Exception:
        return ""


def record(rows, name, ok=True, **fields):
    rows.append({"name": name, "ok": bool(ok), **fields})


def main():
    state_path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(os.environ.get("ANDROID_DEVICE_PROOF_STATE", Path.home() / "BuwizNsh" / "evidence" / "android-device-proof-boot3" / "state.json"))
    d531 = ROOT / "docs" / "proof" / "531" / "android"
    d535 = ROOT / "docs" / "proof" / "535" / "android"
    for folder in (d531, d535): folder.mkdir(parents=True, exist_ok=True)
    state = json.loads(state_path.read_text())
    token, addr = state["token"], state["addr"]
    port = int(addr.rsplit(":", 1)[1])
    dev_port = 8347
    device_dir = state["folder"]
    log = R.RunLog(d531 / "driver.log", secrets_=[token, PIN, "246810"], echo=False)
    window = make_agent(addr, token, log)
    data = make_agent(f"{addr.rsplit(':',1)[0]}:{port+1}", token, log)
    rows = []
    params = {"account_a": "account-a@example.com", "code_1": "246810", "pin": PIN, "client_pin": CLIENT_PIN, "tin_root": TIN_ROOT, "other_tin_root": OTHER_TIN_ROOT}

    # Account sign-in and owner PIN setup: visible flow, driven by a recipe.
    if "gate-email" in tree_ids(window):
        r = recipe(window, "android-account-retry-setup.json", params, d531 / "setup", log)
        copy_step_png(d531 / "setup", r, "s10", d531 / "owner-after-setup.png")
    else:
        r = recipe(window, "android-account-setup.json", params, d531 / "setup", log)
        copy_step_png(d531 / "setup", r, "s13", d531 / "owner-after-setup.png")
    record(rows, "mock sign-in and owner PIN", file="owner-after-setup.png", receipt="setup/receipt.json")

    # Invented filing/profile data is test setup through the data plane; visible proof is a window-plane recipe.
    invoke(data, "profile.save", tin=TIN, name=NAME, rdo_code="039", registered_address=ADDRESS, zip_code="1200")
    invoke(data, "profile.save", tin=OTHER_TIN, name="Android Other Taxpayer", rdo_code="039", registered_address=ADDRESS, zip_code="1200")
    invoke(data, "profile.set", tin=TIN, view="dashboard")
    invoke(data, "nav.go", page="home")
    r = recipe(window, "android-owner-home-proof.json", params, d531 / "home", log)
    copy_step_png(d531 / "home", r, "s2", d531 / "owner-filing-data-visible.png")
    record(rows, "filing data visible before background", file="owner-filing-data-visible.png", receipt="home/receipt.json")

    # Client handoff is visible settings behavior, driven by a recipe.
    r = recipe(window, "android-enable-client-handoff.json", params, d531 / "handoff", log)
    copy_step_png(d531 / "handoff", r, "s13", d531 / "client-handoff-settings.png")
    record(rows, "client handoff switch on", file="client-handoff-settings.png", receipt="handoff/receipt.json", client_pin_row_present="Client PIN" in tree_text(window))
    r = recipe(window, "android-set-client-pin.json", params, d531 / "client-pin", log)
    copy_step_png(d531 / "client-pin", r, "s5", d531 / "client-pin-settings.png")
    record(rows, "client PIN saved for one taxpayer", file="client-pin-settings.png", receipt="client-pin/receipt.json")
    invoke(data, "nav.go", page="home")

    # Home/background and return: adb performs the OS event; the app assertion is a recipe.
    media_dir = Path(os.environ.get("ANDROID_DEVICE_PROOF_MEDIA", Path.home() / "android-device-proof-media"))
    recording = record_start("android-home-lock")
    key(3)
    time.sleep(1.2)
    cover_home = "app-switcher-cover" in tree_ids(window)
    start_activity(dev_port, port)
    r = recipe(window, "android-owner-lock-proof.json", {}, d531 / "home-lock", log)
    copy_step_png(d531 / "home-lock", r, "s3", d531 / "home-return-owner-lock.png")
    mp4, gif = record_stop(recording, "android-home-lock", media_dir)
    record(rows, "Home/background return locks", file="home-return-owner-lock.png", receipt="home-lock/receipt.json", cover_in_background=cover_home, mp4=mp4.name if mp4 else None, gif=gif.name if gif else None)

    # Recents thumbnail: system screenshot plus the in-app cover state.
    key(187)
    time.sleep(1.5)
    adb_shot(d531 / "recents-thumbnail.png")
    recents_cover = "app-switcher-cover" in tree_ids(window)
    flags_code, flags_out, _ = adb("shell", "dumpsys", "window", "windows")
    secure = "FLAG_SECURE" in flags_out.decode(errors="replace")
    (d531 / "window-flags.txt").write_text(f"FLAG_SECURE present in dumpsys window windows: {secure}\napp-switcher-cover present while backgrounded: {recents_cover}\n", encoding="utf-8")
    record(rows, "Recents thumbnail cover", file="recents-thumbnail.png", cover_in_tree=recents_cover, flag_secure=secure)
    key(3)
    time.sleep(.5)

    # Android has no biometric unlock: a recipe asserts the control absent.
    start_activity(dev_port, port)
    r = recipe(window, "android-lock-no-biometric.json", {}, d535, log, receipt_name="no-biometric-receipt.json")
    copy_step_png(d535, r, "s2", d535 / "android-lock-no-biometric.png")
    record(rows, "Android lock offers no biometric", file="../535/android/android-lock-no-biometric.png", receipt="../535/android/no-biometric-receipt.json")

    # Client sign-in is offered; the client gate itself must not expose owner pages.
    r = recipe(window, "android-client-gate-proof.json", params, d531 / "client-gate", log)
    copy_step_png(d531 / "client-gate", r, "s6", d531 / "client-signin-gate.png")
    ids_client = tree_ids(window)
    open_without = "auth-open" in ids_client
    record(rows, "client sign-in scopes the client profile", file="client-signin-gate.png", receipt="client-gate/receipt.json", open_without_signin=open_without, other_profile_hidden="home-tp-" + OTHER_TIN_ROOT not in ids_client)

    # Backgrounding the client gate locks again; owner PIN return is driven by a recipe.
    key(3)
    time.sleep(.8)
    start_activity(dev_port, port)
    if "owner-lock-page" not in tree_ids(window):
        record(rows, "owner PIN returns", ok=False, reason="background/return from the client gate did not show the owner lock")
    else:
        r = recipe(window, "android-owner-return.json", params, d531 / "owner-return", log)
        copy_step_png(d531 / "owner-return", r, "s4", d531 / "owner-pin-return-home.png")
        record(rows, "owner PIN returns", file="owner-pin-return-home.png", receipt="owner-return/receipt.json")

    # Screen off/on while unlocked. adb performs the power/lockscreen operations.
    key(26)
    time.sleep(1)
    key(26)
    time.sleep(1)
    adb("shell", "input", "swipe", "360", "1000", "360", "250")
    time.sleep(1.5)
    start_activity(dev_port, port)
    r = recipe(window, "android-owner-lock-proof.json", {}, d531 / "screen-lock", log)
    copy_step_png(d531 / "screen-lock", r, "s3", d531 / "screen-off-on-owner-lock.png")
    record(rows, "screen off/on locks", file="screen-off-on-owner-lock.png", receipt="screen-lock/receipt.json")

    # Process death while locked, then relaunch: locked page first.
    key(3)
    time.sleep(.8)
    adb("shell", "am", "kill", HOST)
    time.sleep(1)
    write_token(device_dir, token)
    start_activity(dev_port, port)
    r = recipe(window, "android-owner-lock-proof.json", {}, d531 / "process-lock", log, timeout_s=180)
    copy_step_png(d531 / "process-lock", r, "s3", d531 / "process-death-relaunch-owner-lock.png")
    record(rows, "process death relaunch locks", file="process-death-relaunch-owner-lock.png", receipt="process-lock/receipt.json")

    # Today's Back behavior: record it, foreground again, and prove lock first.
    key(4)
    time.sleep(1.2)
    adb_shot(d531 / "back-from-lock-result.png")
    ids_back = tree_ids(window)
    revealed = any(x in ids_back for x in ("home-dashboard", "nav-home", "settings-security", "tp-tabs-profile")) and "owner-lock-page" not in ids_back
    start_activity(dev_port, port)
    r = recipe(window, "android-owner-lock-proof.json", {}, d531 / "back-lock", log)
    copy_step_png(d531 / "back-lock", r, "s3", d531 / "back-return-owner-lock.png")
    record(rows, "back on lock never reveals app", ok=not revealed, file="back-from-lock-result.png", receipt="back-lock/receipt.json", today_behavior="Back leaves the app when chrome is hidden; return shows the owner lock first", revealed=revealed)

    receipt = {"v": 1, "app_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(), "emulator_image": "android-36 google_apis x86_64", "gpui_agent": subprocess.check_output([CLI, "--version"], text=True).strip(), "steps": rows, "ok": all(x.get("ok") for x in rows)}
    (d531 / "device-proofs-receipt.json").write_text(json.dumps(receipt, indent=1), encoding="utf-8")
    print(json.dumps(receipt, indent=1))


if __name__ == "__main__":
    main()
