driver: gpui-agent-cli 0.5.0

# #1188 — BIR Form 2000 print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `cb80fd933503a0c1f4e64697180f39fb46c2ef89` (`feat/canvas-2000`, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-2000-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2000-suite` | `cb80fd933` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `cb80fd933` | 2/2 pass |

## Recipe portability additions for Windows

One variant, the same per-system shape the macOS entry uses: on Windows the schedule-1 row editor closes on the FIRST press of its done button, exactly as it does on macOS, so the main fill recipe's second press (`sched1-done-2`) has no target. Added `agent-recipes/e2e/canvas-2000-fill-windows.json` — byte-identical to the existing `canvas-2000-fill-macos.json`, which simply omits that second press — and named it in the `fill-2000` entry of both `canvas-2000-before-suite.json` and `canvas-2000-suite.json` as `"windows": "canvas-2000-fill-windows.json"`. Nothing else changed; no step was weakened for any system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1.png` (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the month comb 01/2026 (Item 1), the sheets comb 04 (Item 3), TIN comb with its dash separators (Item 4), RDO comb (Item 5), ZIP comb 1100 (Item 7A), and every amount row — 14, 15D, 16, 17D, 18, 19. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. No field value in this form takes more than one line in the web view, so the multi-line text question does not arise here. Differences are limited to the ~1-2 px vertical paper offset between the two paths and glyph anti-aliasing.

## Windows page-2 pair added, run date (Manila): 2026-12-12

`pair-100-p2.png` — the missing 100% pair for page 2 (web left, canvas right), from this machine's BEFORE lane at base `91a317349` (`canvas-2000-before-suite` 3/3 pass) and AFTER lane at `e6557cac` (`canvas-2000-suite` 4/4 pass, `p718-suite` 2/2 pass, `p716-suite` 5/5 pass). Schedule 1 row DS101 carries tax base 12,345,678.90 and tax due 123,456.79; every digit, comb tick, separator and decimal point matches between web view and canvas.
