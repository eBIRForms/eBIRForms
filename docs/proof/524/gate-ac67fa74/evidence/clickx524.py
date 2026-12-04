import ctypes
import sys
import time
from pathlib import Path
log = Path(sys.argv[1])
deadline = time.time() + 90
while time.time() < deadline:
    try:
        if "planted-first" in log.read_text(errors="ignore"):
            break
    except OSError:
        pass
    time.sleep(0.2)
time.sleep(16.5)
ctypes.windll.user32.SetCursorPos(1423, 11)
ctypes.windll.user32.mouse_event(2, 0, 0, 0, 0)
ctypes.windll.user32.mouse_event(4, 0, 0, 0, 0)
print("clicked native close X")
