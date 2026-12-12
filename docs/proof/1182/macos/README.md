driver: gpui-agent-cli 0.5.0

# #1182 — BIR Form 0619F print preview on the native canvas — macOS proof

run date (Manila): 2026-12-12

- **BEFORE commit**: `91a317349fd00dead106a394676b11a7fd299ad9` (HTML web-view preview)
- **AFTER commit**: `40216bad05ff502e910f034c14e2e0127e74fd14` (native Canvas preview)
- **macOS web-sheet movement**: the WKWebView's semantic `print-sheet` node is not marked scrollable, so the macOS BEFORE variant delivers the same scroll deltas as a point scroll over the sheet; no app control is scrolled for filling.

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-0619f-before-suite` | `91a31734` | 3/3 pass (setup-0619f/fill-0619f/sheet-0619f) |
| `canvas-0619f-suite` | `40216bad` | 4/4 pass (setup-0619f/fill-0619f/sheet-0619f/guide-0619f) |
| `p718-suite` | `40216bad` | 2/2 pass (setup-2551q/proof) |

## 100% pairs

- `pair-fit.png`
- `pair-100-p1-top.png`
- `pair-100-p1-bottom.png`

run date (Manila): 2026-12-12

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1-top.png` and every crop pair in `crops/` (web above, canvas below, 400%): TIN comb (Item 6), RDO comb (Item 7), month and due-date digit combs (Items 1-2), tax-type code WB (Item 5), ZIP (Item 9A), contact-number comb (Item 10), the ATC cells WMF10/WMF20, every amount row 13-19 and the Part III combs. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the ~1-2 px vertical paper offset between the two paths, slightly tighter row pitch on the canvas deep in the sheet, and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
