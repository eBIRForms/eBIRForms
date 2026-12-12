driver: gpui-agent-cli 0.5.0

# #1196 — BIR Form 1600-VT print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `427428693d5ec43cb32044f0821df4955954f3bf` (`feat/canvas-1600vt`, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-1600vt-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1600vt-suite` | `427428693` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `427428693` | 2/2 pass |

## Recipe portability additions for Windows

`"may_scroll": {"windows": ["set-sheets"]}` added to the `fill-1600vt` entry of both `canvas-1600vt-suite.json` and `canvas-1600vt-before-suite.json`: at this desk's window size the step's control sits below the fold and the driver must scroll to it, the same reason the macOS entries carry their own list. Nothing else changed; no step weakened for any system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the month comb 012026 (Item 1) with the Amended/Any-Tax-Withheld Yes ticks and the sheets count 02, the TIN comb 000-123-453-00000 with its dashes (Item 5), the RDO comb 039 (Item 6), ZIP 1100 (Item 8A), and the amounts of Items 18-27 (the 12,345.67 of Item 19, 5,000.00 of Item 20, totals 17,345.67 and -17,345.67). Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. No field value in this form takes more than one line in the web view, so the multi-line text question does not arise here. Differences are limited to the vertical paper offset between the two paths and glyph anti-aliasing.
