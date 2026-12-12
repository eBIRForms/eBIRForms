driver: gpui-agent-cli 0.5.0

# #1189 — BIR Form 1600-WP print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `c9376092165e9222098925b24392793ddb17b6c5` (`feat/canvas-1600wp`, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-1600wp-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1600wp-suite` | `c93760921` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `c93760921` | 2/2 pass |

## Recipe portability additions for Windows

None. Every step of every recipe ran as committed on this system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the period From/To combs 01112026 (Item 1), the TIN comb 000 123 453 0000 (Item 5), the RDO comb 039 (Item 6), the sheets-attached 02 (Item 3) with the Yes ticks of Items 2 and 4, ZIP 1100 (Item 10), and the amounts 12,345.67 / -12,345.67 (Items 13-16). Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. No field value in this form takes more than one line in the web view (the multi-line nature-of-payment texts in Part II are printed form content, not entered values), so the multi-line text question does not arise here. Differences are limited to the ~1-2 px vertical paper offset between the two paths and glyph anti-aliasing.

## Re-proof at the `feat/canvas-field-lines` merge — split boxes of Items 8 and 9

Re-run at `c09746ab0` on the same desk: `canvas-1600wp-suite` 4/4 pass (setup, fill, sheet, guide) and `p718-suite` 2/2 pass, zero recipe changes. **Split boxes** — `crops/split-item8.png` and `crops/split-item9.png`, web view beside canvas at the same scale and width: Item 8 renders `JUANA SANTOS GENERAL MERCHANDISE TRADING AND INTEGRATED LOGISTICS SERVICES CORPORATION PHILIPPINES` / `INCORPORATED METRO MANILA BRANCH` in two lines on the canvas, and Item 9 renders `UNIT 1408 FOURTEENTH FLOOR EAST TOWER EXCHANGE BUILDING COMMONWEALTH AVENUE DILIMAN` / `QUEZON CITY METRO MANILA PHILIPPINES` in two lines — each the same break and placement as in the web view.

**Windows re-take of the web side, run date (Manila): 2026-12-12.** Both sides of the two split crops now come from the same Windows run at the same zoom: the web side is this machine's BEFORE lane at base `91a317349` (`canvas-1600wp-before-suite` 3/3 pass) and the canvas side is the AFTER lane at `e55d074f` (`canvas-1600wp-suite` 4/4 pass, `p718-suite` 2/2 pass, `p716-suite` 5/5 pass), replacing the earlier crop whose web side was the committed upstream capture. Same break, same placement, same digits on both sides.
