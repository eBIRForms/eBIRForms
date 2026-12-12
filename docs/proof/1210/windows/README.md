driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1210 — BIR Form 2552 print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview; base of this branch, which does not contain 91a317349)
- **AFTER commit**: `44981f645` (`feat/canvas-2552` at the merge of the shared form-list hardening); app_commit of every report verified against it

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-2552-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2552-suite` | `44981f64` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `44981f64` | 2/2 pass |
| `p716-suite` | `44981f64` | 5/5 pass |

## Recipe portability additions for Windows

None. The branch's recipes ran unchanged.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`. Machine time zone Philippine (UTC+8) for the run date.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the TIN/RDO/ZIP combs, the stockbroker name and registered address each on their single line, the Part II amounts 45,678.90 / 45,679.00 (Items 18/19) with the negative overpayment of Item 20 carrying the minus sign in the same leftmost comb cell as the web view, and the Part IV exempt-transaction amounts 1,234,567.89 / 234,567.89 right-aligned in their column. Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, wrapped, cut, shifted or misrendered. Differences are limited to the ~1-2 px vertical paper offset between the two paths and glyph anti-aliasing.

run date (Manila): 2026-12-12
