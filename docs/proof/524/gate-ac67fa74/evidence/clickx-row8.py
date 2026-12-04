import ctypes
import sys
import time
from pathlib import Path
row = sys.argv[1]
start = time.time()
deadline = start + 90
needle = None
pattern = f"windows-*/04-{row}/relaunch-part-2-shots/003-offer-after-owner-pin.png"
while time.time() < deadline:
    for p in Path(r"C:\Users\Administrator\BuwizNsh\evidence\e2e").glob(pattern):
        try:
            if p.stat().st_mtime >= start - 1:
                needle = p
                break
        except OSError:
            pass
    if needle:
        break
    time.sleep(0.05)
time.sleep(0.25)
ctypes.windll.user32.SetCursorPos(1423, 11)
ctypes.windll.user32.mouse_event(2, 0, 0, 0, 0)
ctypes.windll.user32.mouse_event(4, 0, 0, 0, 0)
print("clicked native close X after offer screenshot", needle)
