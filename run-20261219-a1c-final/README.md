# Android native print: A1c final shape (6f2bc52e8)

Emulator Pixel 7, API 35 arm64, `--accounts mock` (synthetic example.com accounts), 2 jobs, niced; 2026-12-18 15:20-18:36 UTC.
Device steps are adb-driven through Recents and the launcher. Times in events/ are the emulator's local time (UTC+8).

- `report.md`, `recordings/`: the Android native print suite, 13/13 on the 5-minute build of html-removal/android-print-save-pdf 6f2bc52e8 (+ replace recipe).
- (a) Home from the preview: the app's task is removed about 1.9 s later; Recents shows "No recent items"; the launcher opens "Unlock Buwiz Forms" in a new task (`device/a-*`, `events/a-home-from-preview.txt`).
- (b) Picker up, Home, Recents: the card shows the Downloads picker (no form); back to the picker, Back to the preview with no PIN (`device/b-*`).
- (c) Picker up (kept), screen off/on, Back: "Unlock Buwiz Forms", job cancelled, cache empty (`device/c-*`, `events/c-*.txt`).
- (d) Preview up, screen off: the task is removed about 2 s after sleep, cache empty (`events/d-*.txt`).
- (e) All printers, Back, Save as PDF picker, Back out, picker, Save: `device/e-saved-2307.pdf` (43,633 bytes, 1 page), job completed, "Unlock Buwiz Forms" (`device/e-*`).
- The 5-minute limit in the background: Android 14+ freezes the app about 10 s after it leaves (use_freezer, freeze_debounce_timeout=10000), so the limit closes a kept preview the first time the app is started again past it (`events/limit-in-background-frozen.txt`, 20 s test build).
- Late Save past the limit (20 s test build): without a grace the app's CLEAR_TOP landed inside the spooler's write (`events/late-save-without-grace.txt`); with the 1.5 s grace the spooler finishes on its own and the PDF is complete; a late Back lands on the PIN screen (`events/late-save-and-back-with-grace.txt`, `device/late-*`).
