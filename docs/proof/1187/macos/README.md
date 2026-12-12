driver: gpui-agent-cli 0.5.0

# #1187 — BIR Form 0605 print preview on the native canvas — macOS proof

run date (Manila): 2026-12-12

- **BEFORE commit**: `91a317349fd00dead106a394676b11a7fd299ad9` (HTML web-view preview)
- **AFTER commit**: `5adeef22869652d8ca6e2fe1565f37750d9337ea` (native Canvas preview)
- **macOS web-sheet movement**: the WKWebView's semantic `print-sheet` node is not marked scrollable, so the macOS BEFORE variant delivers the same scroll deltas as a point scroll over the sheet; no app control is scrolled for filling.

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-0605-before-suite` | `91a31734` | 3/3 pass (setup-0605/fill-0605/sheet-0605) |
| `canvas-0605-suite` | `5adeef22` | 4/4 pass (setup-0605/fill-0605/sheet-0605/guide-0605) |
| `p718-suite` | `5adeef22` | 2/2 pass (setup-2551q/proof) |

## 100% pairs

- `pair-fit.png`
- `pair-100-p1-top.png`
- `pair-100-p1-bottom.png`

run date (Manila): 2026-12-12

## What the pictures show

Inspected the pair pictures and every crop pair in `crops/` (web view above, canvas below, 400%): the year-ended comb (Item 2, with the preprinted bold "20"), sheets comb (Item 5), TIN comb with tick marks (Item 9), RDO comb (Item 10), ZIP comb (Item 16), telephone box (Item 14), the text amounts of Items 19-21 with their decimal-point cells, and the Part III detail combs. Every digit, comb tick, decimal point and separator matches the web-view reference. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant down the page) and glyph anti-aliasing. Item 12 is the only multi-line field value and is proven in the split crop; no other value wraps or is cut at its box in either rendering.
