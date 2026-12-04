import ctypes
import time
from pathlib import Path
start = time.time()
deadline = start + 90
needle = None
while time.time() < deadline:
    for p in Path(r"C:\Users\Administrator\BuwizNsh\evidence\e2e").glob("windows-*/03-gate524-row6-minimize/relaunch-part-2-shots/003-legacy-after-owner-pin.png"):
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
ctypes.windll.user32.SetCursorPos(1327, 11)
ctypes.windll.user32.mouse_event(2, 0, 0, 0, 0)
ctypes.windll.user32.mouse_event(4, 0, 0, 0, 0)
time.sleep(1.5)
user32 = ctypes.windll.user32
found = []
@ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
def each(hwnd, lparam):
    if user32.IsWindowVisible(hwnd):
        text = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, text, 256)
        if "eBIRForms" in text.value:
            found.append(hwnd)
    return True
user32.EnumWindows(each, 0)
if found:
    user32.ShowWindow(found[0], 9)
    user32.SetForegroundWindow(found[0])
print("minimized and restored", needle, found)
