import glob
import os
import shutil
import sqlite3
import sys
import time
from pathlib import Path

source = Path(sys.argv[1])
mode = sys.argv[2] if len(sys.argv) > 2 else "once"
log_path = Path(sys.argv[3])
copy_path = Path(sys.argv[4]) if len(sys.argv) > 4 else None
start = time.time()
deadline = start + 1800
root = None
room_path = None
state = "need-first"
second_at = 0.0


def log(message):
    with log_path.open("a", encoding="utf-8") as handle:
        handle.write(f"{time.strftime('%H:%M:%S')} {message}\n")
    print(message, flush=True)


def taxpayer_count(path):
    try:
        con = sqlite3.connect(f"file:{path}?mode=ro", uri=True, timeout=0.2)
        try:
            return con.execute("select count(*) from taxpayers").fetchone()[0]
        finally:
            con.close()
    except Exception:
        return None


def owner_pin_set(root):
    path = os.path.join(root, "device.db")
    try:
        con = sqlite3.connect(f"file:{path}?mode=ro", uri=True, timeout=0.2)
        try:
            row = con.execute("select count(*) from owner_lock where pin_phc is not null").fetchone()
            return bool(row and row[0])
        finally:
            con.close()
    except Exception:
        return False


def empty_room_ready(path):
    try:
        con = sqlite3.connect(f"file:{path}?mode=ro", uri=True, timeout=0.2)
        try:
            row = con.execute("select value from settings where key='access_mode'").fetchone()
            return bool(row and row[0])
        finally:
            con.close()
    except Exception:
        return False


def backup_room(src, dst):
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.exists():
        dst.unlink()
    read = sqlite3.connect(f"file:{src}?mode=ro", uri=True, timeout=1)
    try:
        write = sqlite3.connect(dst)
        try:
            read.backup(write)
        finally:
            write.close()
    finally:
        read.close()


log(f"watching mode={mode} source={source}")
while time.time() < deadline:
    if root is None:
        if mode == "device":
            for room_root in glob.glob(r"C:\Users\Administrator\BuwizNsh\agents\e2e-windows-*"):
                try:
                    if os.path.getctime(room_root) < start - 2:
                        continue
                except OSError:
                    continue
                root = room_root
                room_path = None
                log(f"root {root} device-dir-created")
                break
        else:
            candidates = glob.glob(r"C:\Users\Administrator\BuwizNsh\agents\e2e-windows-*\rooms\*\bir_data.db")
            for room in candidates:
                room_root = os.path.dirname(os.path.dirname(os.path.dirname(room)))
                try:
                    if os.path.getctime(room_root) < start - 2:
                        continue
                except OSError:
                    continue
                if mode == "owner":
                    if owner_pin_set(room_root):
                        root = room_root
                        room_path = room
                        log(f"root {root} owner-pin-set")
                        break
                elif mode == "empty-room":
                    if empty_room_ready(room):
                        root = room_root
                        room_path = room
                        log(f"root {root} empty-room-ready")
                        break
                else:
                    count = taxpayer_count(room)
                    if count is not None and count >= 1:
                        root = room_root
                        room_path = room
                        log(f"root {root} taxpayers={count}")
                        break
    else:
        dst = os.path.join(root, "bir_data.db")
        if state == "need-first":
            if not os.path.exists(dst):
                shutil.copy2(source, dst)
                log("planted-first")
                state = "first-planted"
                if mode in ("once", "notnow"):
                    # Keep watching long enough to record whether a successful Add consumes it.
                    first_at = time.time()
        elif state == "first-planted":
            if not os.path.exists(dst):
                log("first-consumed")
                state = "consumed"
                second_at = time.time()
                if mode == "copy" and copy_path is not None and room_path is not None:
                    time.sleep(3)
                    try:
                        backup_room(room_path, copy_path)
                        log(f"room-copy-read-only {copy_path}")
                    except Exception as error:
                        log(f"room-copy-failed {error}")
                    break
                if mode in ("once", "notnow"):
                    break
            elif mode in ("once", "notnow", "copy") and time.time() - start > 120:
                log("first-still-present-after-120s")
                break
        elif state == "consumed":
            if mode == "twice" and time.time() - second_at > 5:
                shutil.copy2(source, dst)
                log("planted-second")
                state = "second-planted"
                second_at = time.time()
            elif mode != "twice":
                break
        elif state == "second-planted":
            if not os.path.exists(dst):
                log("second-consumed-unexpected")
                break
            if time.time() - second_at > 25:
                log("second-still-present")
                break
    time.sleep(0.2)
log(f"watcher-end state={state}")
