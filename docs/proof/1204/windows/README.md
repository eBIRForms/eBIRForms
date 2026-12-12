driver: gpui-agent-cli 0.5.0

# #1204 — BIR Form 2200-S print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `d5ebc836c` (`feat/canvas-2200s` at the `feat/canvas-field-lines` merge, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-2200s-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2200s-suite` | `d5ebc836c` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `d5ebc836c` | 2/2 pass |
| `p716-suite` | `d5ebc836c` | 5/5 pass |

## Recipe portability additions for Windows

None. Every step of every recipe ran as committed on this system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the date comb 01/31/2026 with its slashes and the Amended-No tick (Items 1-3), the TIN comb 000-123-453-00000 (Item 4), the RDO comb 039 (Item 5), ZIP 1100 (Item 7A), and the Part III amount combs of Items 18-26 (excise tax due 13,407.71 wait — every comb digit of Items 18, 20, 22 and 24 as the crops show them) plus the page-2 Schedule 1 rows. No value in this form takes more than one line. Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the vertical paper offset between the two paths and glyph anti-aliasing.
