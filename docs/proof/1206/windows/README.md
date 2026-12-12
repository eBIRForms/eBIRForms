driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1206 — BIR Form 1706 print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview; base of this branch, which does not contain 91a317349)
- **AFTER commit**: `eb4ecd23f` (`feat/canvas-1706`, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-1706-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1706-suite` | `eb4ecd23f` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `eb4ecd23f` | 2/2 pass |
| `p716-suite` | `eb4ecd23f` | 5/5 pass (first form of this batch-4 app code) |

## Recipe portability additions for Windows

`may_scroll: {"windows": ["sheets"]}` on the fill entry of both suite files: the `sheets` type step needed one
scroll-to-reach on this system (the runner scrolled once and asked for the whitelist). Nothing else; no step was
added, removed or reordered.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`. Machine time zone Philippine (UTC+8) for the run date.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the date-of-transaction combs 12122026 with the Amended Yes tick and ATC box (Item 1-3) and sheets attached 04 (Item 4), the seller block JUANA SANTOS / QUEZON CITY / 000-123-453-00000 (Item 6A), taxable base 3,456,789.91 with the 6.0% rate (Items 12-13), tax due 207,407.39, less 12,345.67, payable 195,061.72 (Items 14-16), total amount payable 195,061.72 (Item 18), Schedule 1 location BARANGAY SAN ANTONIO, MAKATI CITY with FMV 2,345,678.90 / 1,111,111.01, and the Schedule 4 amounts. Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. No field value in this form takes more than one line in the web view, so the multi-line text question does not arise here. Differences are limited to the ~1-2 px vertical paper offset between the two paths and glyph anti-aliasing.

run date (Manila): 2026-12-12
