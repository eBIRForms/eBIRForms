driver: gpui-agent-cli 0.5.0

# #1195 — BIR Form 1707-A print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `6961e2e5c` (`feat/canvas-1707a` at the `feat/canvas-field-lines` merge, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-1707a-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1707a-suite` | `6961e2e5c` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `6961e2e5c` | 2/2 pass |
| `p716-suite` | `6961e2e5c` | 5/5 pass |

## Recipe portability additions for Windows

None. Every step of every recipe ran as committed on this system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%, except the split crop where the web view is left and the canvas right at the same scale and width): the year-ended comb 12312026 with the Calendar tick (Items 1-2), the TIN comb 000-123-453-00000 with its dashes (Item 6), the RDO comb 039 (Item 7), ZIP 1100 (Item 9A), the amount combs of Items 13-21, and on page 2 the Schedule 1 rows (selling price 2,345,678.90, cost 1,111,111.01, capital gains 1,234,567.89, tax paid 45,678.90, totals). **Split box** — `crops/split-sched1-stock.png`: Schedule 1 row 1 column (B) renders `PHILIPPINE NATIONAL INDUSTRIAL AND REALTY HOLDINGS` / `CORPORATION` in two lines on the canvas, the same break and placement as in the web view. **Declaration paragraph** — `crops/declaration-justified.png`: the justified lines of the declaration end flush right on the canvas as they do in the web view. Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the vertical paper offset between the two paths and glyph anti-aliasing.
