driver: gpui-agent-cli 0.5.0

# #1187 — BIR Form 0605 print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `fb323801522a8328a0ea6978bd20088e5c938afa` (`feat/canvas-0605`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-0605-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-0605-suite` | `fb323801` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `fb323801` | 2/2 pass |
| `p716-suite` | `fb323801` | 5/5 pass |

## macOS notes

- **No `before-100-p1-bottom.png` on macOS**: the HTML preview is a WKWebView here, and its `print-sheet` node is not scrollable through the driver. The before-suite picks `canvas-0605-sheet-macos-web.json` through the suite entry's `"macos"` variant key; Linux and Windows keep the full recipe with the scroll. The AFTER canvas path scrolls fine on macOS.
- `fill-0605`'s `sheets-type` scrolls once to reach `txtNoOfSheets` on macOS (the window is shorter than the form page); both suites declare it as `"may_scroll": {"macos": ["sheets-type"]}` so Linux keeps its no-scroll strictness.

## The tick question — Item 9 (TIN)

YES: the macOS web view does show the small tick marks between the digits at the bottom of each TIN group (see `crops/item9-tin.png`, web above). The canvas rendering shows the same ticks.

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1-top.png` and every crop pair in `crops/` (web above, canvas below, 400%): year-ended comb (Item 2), due-date comb (Item 4), No. of Sheets and ATC (Items 5-6), return-period comb (Item 7), TIN (Item 9), RDO (Item 10), telephone comb (Item 14), ZIP (Item 16), the text amounts of Items 19, 20A-20D and 21, and the Part III combs. Every digit, tick, decimal point and amount matches the web-view reference; differences are limited to the ~1-2 px paper offset and anti-aliasing.
