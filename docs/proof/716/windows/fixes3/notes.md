# #716 Windows proof — the front-window fix, round 3

- Commit of the app under test: **20a2f4a96bdcf3e2739437e98b04d5caa33d8390** (proof-review/1160-front; the form-guide recipe presses the preview's 100% button and waits 0.8 s before the press on the TIN, so the press is made in the window already in front).
- Date: 2026-12-12 (UTC+8), Windows Server 2022, 1600x1200.
- Driver: gpui-agent-cli 0.5.0. Commands: `just e2e check p716-suite` / `p718-suite` / `p716-other-suite` (0 problems each), then `just e2e windows <suite>` as committed — no recipe edits, no camera, no OS keystrokes, no fixed-coordinate taps.
- Folders: `p716/` the first fully passing cursor-away run (w8-r1, all five recipes, outline included), `p718/` and `p716-other/` the single runs at the same commit. Receipts scrubbed of home paths; `python3 scripts/tracked_home_paths.py` passes.
- Environment notes, plainly: the machine's Shutdown Event Tracker dialog was dismissed (WM_CLOSE) and Chrome for Testing was ended before the runs, because both had been holding the OS foreground. The real pointer rested **outside the app's windows** ((1599,5), the top-right corner of the desktop) for the whole table below; it never moved and was never clicked. Because on this machine a program started from a background shell is **not given the OS foreground** (Windows foreground-lock), the app's first window was given the front **once at launch** by a small helper: it attaches its thread input to the foreground window's thread (AttachThreadInput), calls SetForegroundWindow once, detaches, verifies, writes one line and **exits** — retries at 200 ms for at most 10 s, no input of any kind, no cursor move, gone before the toolbar recipe's key steps. Nothing touched windows, mouse or keyboard during any run.

## The six cursor-away runs at 20a2f4a96

| run | result | press-item17 ms | lit ms | front ms | press-tin ms | tin-lit ms | outline | helper |
|---|---|---|---|---|---|---|---|---|
| w8-r1 | PASS 5/5 | 2291 | 84 | 433 | 2307 | 117 | pass | tries=1 ok |
| w9-r2 | PASS 5/5 | 2291 | 87 | 440 | 2302 | 119 | pass | tries=1 ok |
| w9-r3 | PASS 5/5 | 2305 | 81 | 401 | 2300 | 116 | pass | tries=1 ok |
| w9-r4 | PASS 5/5 | 2294 | 72 | 426 | 2318 | 106 | pass | tries=1 ok |
| w9-r5 | (not a run: the foreground grant failed its 10 s bound twice; harness skipped it per the order) | — | — | — | — | — | — | tries=50 FAIL x2 |
| w9-r6 | PASS 5/5 | 2300 | 86 | 405 | 2313 | 118 | pass | tries=1 ok |

Five passes of five launches that ran; zero misses at Item 17, zero misses at the TIN. Every press that lit took ~2.3 s, as a press that reaches a reactive element does.

## The overlap-cursor runs (same commit, cursor parked at (700,400), inside the overlap of the two windows)

Ordered before the foreground question was understood; every one stopped at `key-100: keybinding_unavailable: app not focused` before reaching the form-guide recipe, so they carry no press data and are omitted here. The overlap effect itself was already established in the investigation runs of the same machine (cursor in the overlap: 5 misses of 5 at the TIN press; with the front steps: passes).

## Reading

At 20a2f4a96 on Windows, with the desk clean and the app given the front once at launch: the press on Item 17 lights Item 17 and unfolds Part II (`lit` 72-87 ms after the press), and the press on the TIN — made in the preview already in front — lights Item 6 (`tin-lit` 106-119 ms). `shot-tin-form-explicit.png` in `p716/` shows Part I unfolded with Item 6 (the TIN) lit.
