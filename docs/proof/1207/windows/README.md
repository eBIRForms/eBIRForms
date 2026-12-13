driver: gpui-agent-cli 0.5.0

run date (Manila): 2026-12-12

# #1207 — BIR Form 2200-M print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview; base of this branch, which does not contain 91a317349)
- **AFTER commit**: `d09c58eb8` (`feat/canvas-2200m` at the merge of the shared form-list hardening, native Canvas preview); app_commit of every report verified against it

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-2200m-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2200m-suite` | `d09c58eb` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `d09c58eb` | 2/2 pass |
| `p716-suite` | `d09c58eb` | 5/5 pass (app code differs from 1706's branch in nsh/src/sheetdoc.rs beyond the form list line and tests) |

## Recipe portability additions for Windows

None. Every step of every recipe ran as committed on this system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`. Machine time zone Philippine (UTC+8) for the run date.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the date combs 01312026 with the Amended No tick and sheets 04 (Items 1-3), the taxpayer name JUANA SANTOS and address QUEZON CITY with ZIP 1100 (Items 6-7A), the excise-tax and credit amounts 12,345,678.99 / 23,456.78 / 1,469,135.78 (Items 16-17C), the Schedule 1 volumes 23,456.78 / 11,111.01 / 12,345.67, and the split box `split-sched1-removal.png`: Schedule 1 row 1 Place of Removal "NORTHERN LUZON MINERAL ZONE" wraps to two lines NORTHERN LUZON / MINERAL ZONE on the canvas with the same break and placement as the web view. The negative amounts (Items 18, 20, 22, 24) carry their minus sign in the same leftmost comb position as the web view — see `item20-24-negatives.png`: -1,469,135.78 twice and the balance -1,814,814.68. Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the ~1-2 px vertical paper offset between the two paths and glyph anti-aliasing.

run date (Manila): 2026-12-12
