driver: gpui-agent-cli 0.5.0

# #1190 — BIR Form 1603Q print preview on the native canvas — macOS proof

run date (Manila): 2026-12-12

- **BEFORE commit**: `91a317349fd00dead106a394676b11a7fd299ad9` (HTML web-view preview)
- **AFTER commit**: `dd61c19095afe2f292f3df68fac0a2754d312da2` (native Canvas preview)
- **macOS web-sheet movement**: the WKWebView's semantic `print-sheet` node is not marked scrollable, so the macOS BEFORE variant delivers the same scroll deltas as a point scroll over the sheet; no app control is scrolled for filling.

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1603q-before-suite` | `91a31734` | 3/3 pass (setup-1603q/fill-1603q/sheet-1603q) |
| `canvas-1603q-suite` | `dd61c190` | 4/4 pass (setup-1603q/fill-1603q/sheet-1603q/guide-1603q) |
| `p718-suite` | `dd61c190` | 2/2 pass (setup-2551q/proof) |

## 100% pairs

- `pair-fit.png`
- `pair-100-p1-top.png`
- `pair-100-p1-bottom.png`
- `pair-100-p2-top.png`

run date (Manila): 2026-12-12

## What the pictures show

Inspected `pair-fit.png`, `pair-100-top.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year comb (Item 1), TIN comb with its slash separators (Item 6), RDO comb (Item 7), ZIP comb (Item 9A) and the amount combs of Items 14-23 including their decimal-point cells. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page — the page heights match within 1 px, so there is no row-pitch compression) and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
