driver: gpui-agent-cli 0.5.0

# #1191 — BIR Form 1601EQ print preview on the native canvas — macOS proof

run date (Manila): 2026-12-12

- **BEFORE commit**: `91a317349fd00dead106a394676b11a7fd299ad9` (HTML web-view preview)
- **AFTER commit**: `d3ba0066c52f14e84031d26cee0a2b9042c07373` (native Canvas preview)
- **macOS web-sheet movement**: the WKWebView's semantic `print-sheet` node is not marked scrollable, so the macOS BEFORE variant delivers the same scroll deltas as a point scroll over the sheet; no app control is scrolled for filling.

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1601eq-before-suite` | `91a31734` | 3/3 pass (setup-1601eq/fill-1601eq/sheet-1601eq) |
| `canvas-1601eq-suite` | `d3ba0066` | 4/4 pass (setup-1601eq/fill-1601eq/sheet-1601eq/guide-1601eq) |
| `p718-suite` | `d3ba0066` | 2/2 pass (setup-2551q/proof) |

## 100% pairs

- `pair-fit.png`
- `pair-100-p1-top.png`
- `pair-100-p1-bottom.png`
- `pair-100-p2-top.png`

run date (Manila): 2026-12-12

## What the pictures show

Inspected `pair-fit.png`, `pair-100-top.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year comb (Item 1), TIN comb with its slash separators (Item 6), RDO comb (Item 7), ZIP comb (Item 9A), the ATC table rows 13-18, and the amount combs of Items 20-31 including the negative Items 26 and 31 (-17345.67). Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page — the page heights match within 1 px, so there is no row-pitch compression) and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
