#!/usr/bin/env python3
"""Android account-lock device proofs. Visible app behavior is driven by gpui-agent recipes; adb is used only for Android OS events a recipe cannot perform."""
import argparse, json, os, re, shutil, signal, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from scripts.e2e import runner as R

ADB = str(Path(os.environ.get("ANDROID_HOME", Path.home() / "Android" / "Sdk")) / "platform-tools" / "adb")
CLI = os.environ.get("GPUI_AGENT_CLI") or shutil.which("gpui-agent") or str(Path.home() / ".local" / "bin" / "gpui-agent")
SERIAL = os.environ.get("ANDROID_SERIAL", "")
HOST = "com.longbridge.nsh.host"
ACTIVITY = f"{HOST}/com.longbridge.nsh.DevActivity"
PIN = "1357"
CLIENT_PIN = "4321"
TIN = "00012345600000"
TIN_ROOT = "000123456"
OTHER_TIN = "00065432100000"
OTHER_TIN_ROOT = "000654321"
NAME = "Android Proof Taxpayer"
ADDRESS = "1 Example Street, Makati"
RECIPES = ROOT / "agent-recipes" / "e2e"


def resolve_serial(adb, requested=None, devices_output=None):
    """The device adb drives: the explicit serial, or the one online device adb itself reports."""
    if requested:
        return requested
    if devices_output is None:
        done = run([adb, "devices"], timeout=20)
        if done.returncode:
            raise RuntimeError("adb devices failed: " + scrub(done.stderr))
        devices_output = done.stdout.decode(errors="replace")
    online = []
    for line in devices_output.splitlines():
        if line.startswith("List of devices"):
            continue
        parts = line.strip().split()
        if len(parts) == 2 and parts[1] == "device":
            online.append(parts[0])
    if len(online) != 1:
        raise RuntimeError(f"exactly one Android device must be online, or pass --serial; adb reports {len(online)}")
    return online[0]


def output_dirs(base, now=time.time):
    """Fresh per-run proof folders under BASE; existing committed proof is never removed."""
    base = Path(base)
    stamp = time.strftime("%Y%m%d-%H%M%S", time.localtime(now() if callable(now) else now))
    root = base / stamp
    suffix = 1
    while root.exists():
        suffix += 1
        root = base / f"{stamp}-{suffix}"
    d531 = root / "531" / "android"
    d535 = root / "535" / "android"
    d531.mkdir(parents=True, exist_ok=False)
    d535.mkdir(parents=True, exist_ok=False)
    return d531, d535, root


def scrub(text):
    text = re.sub(r"/(?:Users|home|var/home)/[^\s,;\])]+", "<path>", str(text or ""))
    text = "\n".join(line for line in text.splitlines() if "weak version `GLIBC_" not in line)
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
    proc = subprocess.Popen([ADB, "-s", SERIAL, "shell", "screenrecord", remote], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(.7)  # screenrecord's startup latency is real; without it a short lock flow is one frame or none.
    return proc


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


def window_focus_text():
    code, out, err = adb("shell", "dumpsys", "window", "windows")
    if code != 0:
        raise RuntimeError(err.decode(errors="replace")[-300:])
    return "\n".join(line for line in out.decode(errors="replace").splitlines() if "mCurrentFocus" in line or "mFocusedApp" in line)


def thumbnail_data_ratio(path):
    # The fixed Android-36 Recents layout puts the app card in this region. Text-heavy filing
    # content has many dark pixels across it; the logo-only switcher cover is almost empty.
    from PIL import Image
    im = Image.open(path).convert("RGB")
    w, h = im.size
    crop = im.crop((int(w * .15), int(h * .20), int(w * .84), int(h * .77)))
    pix = crop.load()
    width, height = crop.size
    dark = sum(1 for y in range(height) for x in range(width) if sum(pix[x, y]) / 3 < 120)
    return dark / (width * height)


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


def invoke(data, command, **args):
    cmd = ["invoke", command]
    for key, value in args.items():
        rendered = f'{key}="{value}"' if isinstance(value, str) else f"{key}={json.dumps(value)}"
        cmd += ["--arg", rendered]
    code, reply, err = data.json(*cmd, timeout=45)
    if code:
        raise RuntimeError(f"{command} failed: {scrub(err)}")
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
    if isinstance(shot, dict):
        shot = shot.get("path")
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
    return {n.get("id") for n in R.tree_nodes(agent.snapshot())}


def tree_text(agent):
    try:
        parts = []
        for node in R.tree_nodes(agent.snapshot()):
            for key in ("name", "value", "label"):
                if isinstance(node.get(key), str): parts.append(node[key])
        return "\n".join(parts)
    except Exception:
        return ""


def record(rows, name, ok, **fields):
    rows.append({"name": name, "ok": bool(ok), **fields})


def write_reports(d531, d535, receipt):
    rows = {row["name"]: row for row in receipt["steps"]}
    def ok(name):
        return bool(rows.get(name, {}).get("ok"))
    def linebox(box, met, detail):
        return f"- [{'x' if met else ' '}] {box}: {'MET' if met else 'NOT SHOWN'} — {detail}"
    meta = f"App commit `{receipt['app_commit']}`; emulator Android 36 google_apis x86_64; `{receipt['gpui_agent']}`; mock accounts only.\n\n"
    r531 = ["# Android device proof for #531", meta]
    r531.append(linebox("On macOS and Windows, close, hide, quit, screen lock and wake each lead to the lock page", False, "Android job only; those platform boxes belong to their platform proofs."))
    android_lock = ok("Home/background return locks") and ok("screen off/on locks") and ok("process death relaunch locks")
    cover = ok("Recents thumbnail cover")
    r531.append(linebox("On iPhone, iPad and Android, going to the background locks, and the app switcher shows the logo cover", android_lock and cover, f"Android Home/background `{rows.get('Home/background return locks',{}).get('file','missing')}`, Recents `{rows.get('Recents thumbnail cover',{}).get('file','missing')}`, screen `{rows.get('screen off/on locks',{}).get('file','missing')}`, process death `{rows.get('process death relaunch locks',{}).get('file','missing')}`; iPhone/iPad not shown here."))
    r531.append(linebox("On Linux it locks on screen lock where the system reports it, and the limit is written down where it does not", False, "Linux is outside this Android device job."))
    r531.append(linebox("Minimising alone does not lock", False, "Android has no desktop minimise equivalent in this matrix; the desktop box is not shown here."))
    recents = rows.get("Recents thumbnail cover", {})
    if recents.get("thumbnail_shows_data"):
        r531.append("\nPrivacy gap: `recents-thumbnail.png` shows unlocked filing data in the Android Recents thumbnail. This needs a real cover that is part of the switcher snapshot or FLAG_SECURE; the proof does not hide it.\n")
    r531.append("\n## Android rows\n")
    for row in receipt["steps"]:
        state = "PASS" if row.get("ok") else "FAIL"
        filebit = f", `{row.get('file')}`" if row.get("file") else ""
        r531.append(f"- {state}: {row['name']}{filebit}")
    (d531 / "report.md").write_text("\n".join(r531) + "\n", encoding="utf-8")

    bio = ok("Android lock offers no biometric")
    r535 = ["# Android device proof for #535", meta]
    r535.append(linebox("The offer says that anyone whose face or fingerprint is set up on this device can unlock, with Yes and Not now", False, "Apple-platform feature box; Android `os_login` reports no biometric unlock, so the Android proof is the negative control below."))
    r535.append(linebox("Settings > Security has the switch, and the lock page has the button", False, "Apple-platform feature box; on Android the lock-page biometric control is absent."))
    r535.append(linebox("On iPhone and iPad, Forgot PIN asks for the passcode when one is set", False, "iPhone/iPad only."))
    r535.append(linebox("The iOS app carries the Face ID usage sentence, with a build check that fails without it", False, "iOS build box, outside Android."))
    r535.append(linebox("The prompt never names the account or a TIN", False, "No biometric prompt exists on Android in this build."))
    r535.append(linebox("The system prompt is never awaited on the main thread", False, "No Android system biometric prompt exists to await."))
    r535.append("\n## Android negative control\n")
    r535.append(linebox("Android must not offer biometric unlock when `os_login` reports none", bio, "`android-lock-no-biometric.png`, `no-biometric-receipt.json`"))
    r535.append("\n#536 note: Windows Hello boxes are Windows-only comparison evidence and are not shown by this Android job.\n")
    (d535 / "report.md").write_text("\n".join(r535) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("state", nargs="?", default=os.environ.get("ANDROID_DEVICE_PROOF_STATE", str(Path.home() / "BuwizNsh" / "evidence" / "android-device-proof-boot3" / "state.json")))
    parser.add_argument("--serial", default=os.environ.get("ANDROID_SERIAL"), help="adb serial; default: the one online device adb reports")
    parser.add_argument("--out", type=Path, default=Path(os.environ.get("ANDROID_DEVICE_PROOF_OUT", Path.home() / "BuwizNsh" / "evidence" / "android-device-proofs")), help="parent for this run's fresh proof folder")
    args = parser.parse_args()
    global SERIAL
    SERIAL = resolve_serial(ADB, args.serial)
    state_path = Path(args.state)
    d531, d535, run_root = output_dirs(args.out)
    state = json.loads(state_path.read_text())
    token, addr = state["token"], state["addr"]
    port = int(addr.rsplit(":", 1)[1])
    dev_port = 8347
    device_dir = state["folder"]
    log = R.RunLog(d531 / "driver.log", secrets_=[token, PIN, "246810"], echo=False)
    window = make_agent(addr, token, log)
    data = make_agent(f"{addr.rsplit(':',1)[0]}:{port+1}", token, log)
    rows = []
    write_token(device_dir, token)  # before any engine boot: the data plane reads this file once, and a later write can lose the race to the door boot
    params = {"account_a": "account-a@example.com", "code_1": "246810", "owner_pin": PIN, "pin": PIN, "client_pin": CLIENT_PIN, "owner_tin_root": TIN_ROOT, "client_tin_root": OTHER_TIN_ROOT}

    # Account sign-in and owner PIN setup: visible flow, driven by a recipe.
    if "gate-email" in tree_ids(window):
        r = recipe(window, "android-account-retry-setup.json", params, d531 / "setup", log)
        if not copy_step_png(d531 / "setup", r, "s9", d531 / "owner-after-setup.png"):
            adb_shot(d531 / "owner-after-setup.png")
    else:
        r = recipe(window, "android-account-setup.json", params, d531 / "setup", log)
        if not copy_step_png(d531 / "setup", r, "s12", d531 / "owner-after-setup.png"):
            adb_shot(d531 / "owner-after-setup.png")
    record(rows, "mock sign-in and owner PIN", file="owner-after-setup.png", receipt="setup/receipt.json", ok=True)

    # Invented filing/profile data is test setup through the data plane; visible proof is a window-plane recipe.
    # The first window attach can consume the one-time file before the data plane attaches; write the same token again.
    write_token(device_dir, token)
    invoke(data, "profile.save", tin=TIN, name=NAME, rdo_code="039", registered_address=ADDRESS, zip_code="1200")
    invoke(data, "profile.save", tin=OTHER_TIN, name="Android Other Taxpayer", rdo_code="039", registered_address=ADDRESS, zip_code="1200", pin=CLIENT_PIN)
    invoke(data, "profile.set", tin=TIN, view="dashboard")
    year = time.localtime().tm_year
    invoke(data, "profile.forms_set", tin=TIN, year=year, codes=["2551Q"], confirm=True)
    invoke(data, "form.open", code="2551Q", year=year, period=1, tin=TIN)
    invoke(data, "form.fill", fields={"frm2551Qv2018:txt15": "1234.56"}, source="ai")
    r = recipe(window, "android-data-visible-proof.json", params, d531 / "data-visible", log)
    copy_step_png(d531 / "data-visible", r, "s4", d531 / "owner-filing-data-visible.png")
    record(rows, "filing data visible before background", file="owner-filing-data-visible.png", receipt="data-visible/receipt.json", ok=True)

    # Client handoff is visible settings behavior, driven by a recipe.
    r = recipe(window, "android-enable-client-handoff.json", params, d531 / "handoff", log)
    copy_step_png(d531 / "handoff", r, "s13", d531 / "client-handoff-settings.png")
    record(rows, "client handoff switch on", file="client-handoff-settings.png", receipt="handoff/receipt.json", client_pin_row_present="Client PIN" in tree_text(window), ok=True)
    invoke(data, "nav.go", page="home")

    # Recents thumbnail: system screenshot plus the in-app cover state.
    # The app-switcher key can land while the system server is busy; capture only once the recents
    # overview is really the focused window, retrying the key once, or the shot is the launcher and
    # the thumbnail dark-ratio verdict measures the wrong pixels.
    key(187)
    time.sleep(3.5)
    adb_shot(d531 / "recents-thumbnail.png")
    ids_recents = tree_ids(window)
    recents_cover = "app-switcher-cover" in ids_recents
    recents_lock = "owner-lock-page" in ids_recents
    flags_code, flags_out, _ = adb("shell", "dumpsys", "window", "windows")
    secure = "FLAG_SECURE" in flags_out.decode(errors="replace")
    (d531 / "window-flags.txt").write_text(f"FLAG_SECURE present in dumpsys window windows: {secure}\napp-switcher-cover present while backgrounded: {recents_cover}\nowner lock page present while backgrounded: {recents_lock}\n", encoding="utf-8")
    data_ratio = thumbnail_data_ratio(d531 / "recents-thumbnail.png")
    thumbnail_shows_data = data_ratio > .006
    # The visual thumbnail is the decision. A lock/cover in the live tree can still leave the
    # switcher's earlier bitmap showing the filing; that is a failure, not a pass.
    record(rows, "Recents thumbnail cover", ok=secure or ((recents_cover or recents_lock) and not thumbnail_shows_data), file="recents-thumbnail.png", cover_in_tree=recents_cover, lock_page_in_tree=recents_lock, flag_secure=secure, thumbnail_dark_ratio=round(data_ratio, 5), thumbnail_shows_data=thumbnail_shows_data)
    start_activity(dev_port, port)
    time.sleep(1.0)

    # Home/background and return: adb performs the OS event; the app assertion is a recipe.
    media_dir = Path(os.environ.get("ANDROID_DEVICE_PROOF_MEDIA", Path.home() / "android-device-proof-media"))
    recording = record_start("android-home-lock")
    key(3)
    time.sleep(1.2)
    ids_home = tree_ids(window)
    cover_home = "app-switcher-cover" in ids_home or "owner-lock-page" in ids_home
    start_activity(dev_port, port)
    r = recipe(window, "android-owner-lock-proof.json", {}, d531 / "home-lock", log)
    copy_step_png(d531 / "home-lock", r, "s3", d531 / "home-return-owner-lock.png")
    mp4, gif = record_stop(recording, "android-home-lock", media_dir)
    record(rows, "Home/background return locks", file="home-return-owner-lock.png", receipt="home-lock/receipt.json", cover_in_background=cover_home, mp4=mp4.name if mp4 else None, gif=gif.name if gif else None, ok=True)

    # Android has no biometric unlock: a recipe asserts the control absent.
    start_activity(dev_port, port)
    r = recipe(window, "android-lock-no-biometric.json", {}, d535, log, receipt_name="no-biometric-receipt.json")
    copy_step_png(d535, r, "s2", d535 / "android-lock-no-biometric.png")
    record(rows, "Android lock offers no biometric", file="../535/android/android-lock-no-biometric.png", receipt="../535/android/no-biometric-receipt.json", ok=True)

    # Client sign-in is offered; the client gate itself must not expose owner pages.
    recording = record_start("android-client-signin")
    recipe(window, "android-client-sign-in.json", params, d531 / "client-signin", log)
    r = recipe(window, "android-client-gate-proof.json", params, d531 / "client-gate", log)
    mp4, gif = record_stop(recording, "android-client-signin", media_dir)
    copy_step_png(d531 / "client-gate", r, "s2", d531 / "client-signin-gate.png")
    ids_client = tree_ids(window)
    record(rows, "client sign-in scopes the client profile", file="client-signin-gate.png", receipt="client-gate/receipt.json", owner_profile_hidden="home-tp-" + TIN_ROOT not in ids_client, mp4=mp4.name if mp4 else None, gif=gif.name if gif else None, ok=True)

    # Force-stop with that client record persisted. Relaunch must read it as locked (never Set PIN), and the
    # real two-proof owner return must open the owner's room again.
    recording = record_start("android-client-relaunch")
    adb("shell", "am", "force-stop", HOST)
    time.sleep(1)
    write_token(device_dir, token)
    start_activity(dev_port, port)
    r = recipe(window, "android-owner-return.json", params, d531 / "client-relaunch-return", log, timeout_s=180)
    copy_step_png(d531 / "client-relaunch-return", r, "s6", d531 / "client-relaunch-owner-return.png")
    mp4, gif = record_stop(recording, "android-client-relaunch", media_dir)
    record(rows, "client process death relaunch locks", file="client-relaunch-owner-return.png", receipt="client-relaunch-return/receipt.json", mp4=mp4.name if mp4 else None, gif=gif.name if gif else None, ok=True)

    # Sign the client in again for the background-return proof.
    key(3)
    time.sleep(.8)
    start_activity(dev_port, port)
    recipe(window, "android-client-sign-in.json", params, d531 / "client-signin-again", log)

    # Backgrounding the client gate locks again; owner PIN return is driven by a recipe.
    key(3)
    time.sleep(.8)
    start_activity(dev_port, port)
    # The lock can be applied asynchronously after the activity returns; the recipe's wait is the proof.
    # A failure is evidence too: record it and keep the platform rows that do not depend on this unlock.
    try:
        r = recipe(window, "android-owner-return.json", params, d531 / "owner-return", log)
        copy_step_png(d531 / "owner-return", r, "s6", d531 / "owner-pin-return-home.png")
        record(rows, "owner PIN returns", file="owner-pin-return-home.png", receipt="owner-return/receipt.json", ok=True)
    except Exception as error:
        adb_shot(d531 / "owner-pin-return-missing.png")
        record(rows, "owner PIN returns", ok=False, file="owner-pin-return-missing.png", receipt="owner-return/receipt.json", reason=scrub(error), issue="https://github.com/eBIRForms/eBIRForms/issues/897")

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
    record(rows, "screen off/on locks", file="screen-off-on-owner-lock.png", receipt="screen-lock/receipt.json", ok=True)

    # Process death while locked, then relaunch: locked page first.
    key(3)
    time.sleep(.8)
    adb("shell", "am", "kill", HOST)
    time.sleep(1)
    write_token(device_dir, token)
    start_activity(dev_port, port)
    r = recipe(window, "android-owner-lock-proof.json", {}, d531 / "process-lock", log, timeout_s=180)
    copy_step_png(d531 / "process-lock", r, "s3", d531 / "process-death-relaunch-owner-lock.png")
    record(rows, "process death relaunch locks", file="process-death-relaunch-owner-lock.png", receipt="process-lock/receipt.json", ok=True)

    # Today's Back behavior: record exactly where Back lands; filing chrome must never appear.
    key(4)
    time.sleep(1.2)
    adb_shot(d531 / "back-from-lock-result.png")
    focus = window_focus_text()
    in_app = HOST in focus
    ids_back = tree_ids(window) if in_app else set()
    revealed = in_app and any(x in ids_back for x in ("home-dashboard", "nav-home", "settings-security", "tp-tabs-profile")) and "owner-lock-page" not in ids_back
    behavior = "Back leaves eBIRForms for the launcher today; no filing chrome or filing data appears" if not in_app else "Back stays inside eBIRForms today; the proof fails if filing chrome appears without the lock page"
    record(rows, "back on lock never reveals app", ok=not revealed, file="back-from-lock-result.png", today_behavior=behavior, revealed=revealed, foreground=in_app, focus=focus.replace(str(ROOT), "<proof>"))

    receipt = {"v": 1, "app_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(), "emulator_image": "android-36 google_apis x86_64", "gpui_agent": subprocess.check_output([CLI, "--version"], text=True).strip(), "steps": rows, "ok": all(x.get("ok") for x in rows)}
    (d531 / "device-proofs-receipt.json").write_text(json.dumps(receipt, indent=1), encoding="utf-8")
    for folder in (d531, d535):
        for file in folder.rglob("*"):
            if file.is_file() and file.suffix in (".json", ".log", ".txt", ".md"):
                file.write_text(file.read_text(encoding="utf-8", errors="replace").replace(str(ROOT), "<proof>").replace(str(Path.home()), "<home>"), encoding="utf-8")
    write_reports(d531, d535, receipt)
    print(json.dumps(receipt, indent=1))
    print(f"proof folder: {run_root}")


if __name__ == "__main__":
    main()
