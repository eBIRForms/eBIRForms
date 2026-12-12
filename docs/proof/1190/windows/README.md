driver: gpui-agent-cli 0.5.0

# #1190 — BIR Form 1603Q print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `080e16cc390b8024612be99840cff3b708d2f8ba` (`feat/canvas-1603q`, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-1603q-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1603q-suite` | `080e16cc3` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `080e16cc3` | 2/2 pass |

## Recipe portability additions for Windows

`"may_scroll": {"windows": ["set-amended"]}` added to the `fill-1603q` entry of both `canvas-1603q-suite.json` and `canvas-1603q-before-suite.json`: at this desk's window size the step's control sits below the fold and the driver must scroll to it, the same reason the macOS entries carry their own list. Nothing else changed; no step weakened for any system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the year comb 2026 with the 1st-quarter tick (Items 1-2), the TIN comb 000 123 453 0000 (Item 6), the RDO comb 039 (Item 7), ZIP 1100 (Item 9A), the Part II amounts 3,500.00 / 5,000.00 / 7,500.00 / 2,219.18 / 10,000.00 / 19,719.18 / 49,719.18 (Items 14-23), and on page 2 the Schedule 1 rows: monetary value of fringe benefit 6,500.00, the continuation rows 65% -> 1,000,000.00 -> 35% -> 350,000.00 and 75% -> 0.00 -> 25% -> 0.00 with the total 350,000.00. Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. No field value in this form takes more than one line in the web view (the two-line recipient descriptions in Schedule 1 are printed form content, not entered values), so the multi-line text question does not arise here. Differences are limited to the vertical paper offset between the two paths (~half a row in this form) and glyph anti-aliasing.
