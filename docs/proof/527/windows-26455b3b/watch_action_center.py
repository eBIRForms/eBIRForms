import ctypes
import re
import sys
import time
from pathlib import Path

log_path = Path(sys.argv[1])


def key(code, up=False):
    ctypes.windll.user32.keybd_event(code, 0, 2 if up else 0, 0)


def win_a():
    key(0x5B)
    key(0x41)
    time.sleep(0.05)
    key(0x41, True)
    key(0x5B, True)


def esc():
    key(0x1B)
    time.sleep(0.05)
    key(0x1B, True)


def wait_for(pattern):
    rx = re.compile(pattern)
    while True:
        try:
            text = log_path.read_text(encoding="utf-8", errors="ignore")
            if rx.search(text):
                return
        except OSError:
            pass
        time.sleep(0.25)


def capture_window(pattern):
    wait_for(pattern)
    time.sleep(2)
    win_a()
    time.sleep(8)
    esc()


capture_window(r"recipe\s+sign-out-a\s+pass")
capture_window(r"recipe\s+account-b-sign-in\s+pass")
