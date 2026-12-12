driver: gpui-agent-cli 0.5.0

# #1203 — BIR Form 1604-F print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `a4d8a322e` (`feat/canvas-1604f` at the `feat/canvas-field-lines` merge, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-1604f-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1604f-suite` | `a4d8a322e` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `a4d8a322e` | 2/2 pass |
| `p716-suite` | `a4d8a322e` | 5/5 pass |

## Recipe portability additions for Windows

None. Every step of every recipe ran as committed on this system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%, except the split crop where the web view is left and the canvas right at the same scale and width): the year comb 2026 with the Amended-Yes tick (Items 1-3), the TIN comb 000/123/453/00000 (Item 4), the RDO comb 039 (Item 5), ZIP 1100 (Item 7A), and the Schedule 1 rows (1st quarter taxes withheld 123,456.78, penalties 5,432.10, total remitted 128,888.88; the totals row 222,222.21 / 5,432.10 / 227,654.31) plus the Schedule 2/3 zero rows on both pages. **Split box** — `crops/split-sched1-tra.png`: Schedule 1 first quarter TRA/eROR/eAR Number renders `EROR 2026-0012345678` / `QUEZON CITY` in two lines on the canvas, the same break and placement as in the web view. Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the vertical paper offset between the two paths and glyph anti-aliasing.
