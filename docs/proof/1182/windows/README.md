driver: gpui-agent-cli 0.5.0

# #1182 — BIR Form 0619-F print preview on the native canvas — Windows proof

- **System**: Windows Server 2022 (1600x1200, 96 dpi), `nsh 0.8.1+hexuria.1` per nsh/kit-pins.toml, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `d01d23fdf73cbf57d598efd5f626a496075ca221` (`feat/canvas-0619f`, native Canvas preview)

## Suite results (just e2e windows)

| suite | app commit | result |
|---|---|---|
| `canvas-0619f-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-0619f-suite` | `d01d23fdf` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `d01d23fdf` | 2/2 pass |
| `p716-suite` | `d01d23fdf` | 5/5 pass (setup, toolbar-and-keys, form-guide, outline, info) |

## Recipe portability additions for Windows

One entry, added to the `fill-0619f` recipe entry of both `canvas-0619f-before-suite.json` and `canvas-0619f-suite.json`:

```json
"may_scroll": { "windows": ["withheld-yes"] }
```

At the Windows desk's window size the Any-Taxes-Withheld row sits below the fold of the form page, so the driver scrolls once to reach it; macOS needed no such entry. Nothing else was changed in any recipe, and no step was weakened for any system.

## Desk conditions

Shutdown Event Tracker dialog dismissed, Chrome for Testing not running, the pointer parked at (1599,5) outside every window, theme "System". The main window was set wide through the driver's viewport op before every run — 1150 x 750, not the 850 x 625 of earlier batches: at anything under ~1082 wide the app's docked sidebar leaves the form page narrower than the partnav breakpoint (760), the left part navigator does not render, and the fill's `fp-nav-*` steps have no target; this is a width condition of the layout, not a platform difference. The test machine's foreground-lock timeout is 0, so an app started by the runner comes to the front. A one-shot helper (AttachThreadInput + SetForegroundWindow, verify, exit before any recipe input) confirmed the app's first window held the foreground at each launch: every helper line read `tries=1 ok`.

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png` (web left, canvas right) and every crop pair in `crops/` (web above, canvas below, 400%): TIN comb (Item 6), RDO comb (Item 7), month and due-date digit combs (Items 1-2), the Amended/Withheld X boxes and tax-type code WB (Items 3-5), ZIP (Item 9A), contact-number comb (Item 10), the ATC cells WMF10/WMF20 with their amount rows (Items 13-14), every amount row 15-19 including the 18A-18D penalty rows, and the Part III combs. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a ~1-2 px vertical paper offset between the two paths, slightly tighter row pitch on the canvas deep in the sheet (visible by Part III), and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.

## Control re-run at the `feat/canvas-field-lines` merge

`feat/canvas-0619f` merged `#1202` after the proof above. Control at `490328d61` on the same desk: `canvas-0619f-suite` 4/4 pass (setup, fill, sheet, guide) and `p718-suite` 2/2 pass, zero recipe changes. The control pictures (`control-*.png`) and receipts (`control-*.json`) are alongside; the sheet renders as in the after pictures above.
