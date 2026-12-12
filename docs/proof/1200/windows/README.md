driver: gpui-agent-cli 0.5.0

# #1200 — BIR Form 1707 print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `01b6c7fc5` (`feat/canvas-1707` at the `feat/canvas-field-lines` merge, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-1707-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1707-suite` | `01b6c7fc5` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `01b6c7fc5` | 2/2 pass |
| `p716-suite` | `01b6c7fc5` | 5/5 pass |

## Recipe portability additions for Windows

None. Every step of every recipe ran as committed on this system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected the pair pictures (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): the transaction-date comb with the year 2026, the Amended-Yes tick and the ATC II030-Individual tick (Items 1-4), the RDO comb 039 (Item 5), and the Part II amount combs (taxable base 2,345,678.90, cost 1,111,111.01, net capital gain 1,234,567.89, tax due 185,185.18, tax payable 185,185.18) plus the page-2 schedule rows and the TIN comb. This form's only splittable plain-text boxes (Tax Agent Accreditation No., Date of Issue, Date of Expiry) are `hidden` in forms/schema-overrides.json, so no editable value takes more than one line. Every digit, letter, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the vertical paper offset between the two paths and glyph anti-aliasing.
