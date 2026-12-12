driver: gpui-agent-cli 0.5.0

# #1187 — BIR Form 0605 print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `9eb82fbc1` (`feat/canvas-0605` at the `feat/canvas-field-lines` merge, native Canvas preview) — re-proved, after pictures and pairs refreshed (first proof at `e6367b40c`)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-0605-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-0605-suite` | `9eb82fbc1` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `9eb82fbc1` | 2/2 pass |
| `p716-suite` | `e6367b40c` | 5/5 pass (setup, toolbar-and-keys, form-guide, outline, info) |

## Recipe portability additions for Windows

None. Every step of every recipe ran as committed: no fill step needed to scroll at the Windows desk's window size (the `sheets-type` scroll entry the macOS proof needed is not needed here), and the WebView2 HTML preview of the BEFORE suite scrolls through the driver, so no per-system variant was needed either.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## The tick question — Item 9 (TIN)

YES: the Windows web view shows the small tick marks between the digits at the bottom of each TIN group (see `crops/item9-tin.png`, web above), and the canvas rendering shows the same ticks.

## Re-proof at the field-lines head

`crops/split-item12.png` is the split box of this form at 400%, web view beside canvas at the same scale and width: Item 12 (Line of Business/Occupation) renders `RETAIL TRADE AND GENERAL` / `MERCHANDISE SERVICES` in two lines on the canvas, the same break and placement as the web view. The web side of the crop is the committed upstream web-view capture (`docs/proof/1187/before-100-p1-top.png`, same sheet HTML/CSS at the same scale) because the Windows BEFORE pictures of the first proof predate the fill recipe's long value. The after pictures, pairs and receipts in this folder are refreshed from the re-run at `9eb82fbc1`; the older crop pairs of single-line values stand (single-line rendering is unchanged by the field-lines merge).

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png` (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): year-ended comb 12/2026 with the Calendar and 2nd-quarter X boxes (Items 1-3), the due-date comb (Item 4), No. of Sheets 02 and the ATC box (Items 5-6), the return-period comb (Item 7), TIN 000-123-453-00000 (Item 9), RDO 039 (Item 10), the telephone comb (Item 14), ZIP 1100 (Item 16), the amounts of Items 19, 20A-20D and 21 (12,345.67 / 6,789.10 / 5,000.00 / 24,134.77 / 123,456,789.45 / 123,480,924.22), and the Part III combs. Every digit, tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a ~1-2 px vertical paper offset between the two paths, very slightly tighter row pitch on the canvas deep in the sheet, and glyph anti-aliasing.
