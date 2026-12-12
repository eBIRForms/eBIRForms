driver: gpui-agent-cli 0.5.0

# #1189 — BIR Form 1600WP print preview on the native canvas — macOS proof

run date (Manila): 2026-12-12

- **BEFORE commit**: `91a317349fd00dead106a394676b11a7fd299ad9` (HTML web-view preview)
- **AFTER commit**: `ac8091ae5fe3e130b753a13f13199d60acc2322a` (native Canvas preview)
- **macOS web-sheet movement**: the WKWebView's semantic `print-sheet` node is not marked scrollable, so the macOS BEFORE variant delivers the same scroll deltas as a point scroll over the sheet; no app control is scrolled for filling.

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1600wp-before-suite` | `91a31734` | 3/3 pass (setup-1600wp/fill-1600wp/sheet-1600wp) |
| `canvas-1600wp-suite` | `ac8091ae` | 4/4 pass (setup-1600wp/fill-1600wp/sheet-1600wp/guide-1600wp) |
| `p718-suite` | `ac8091ae` | 2/2 pass (setup-2551q/proof) |

## 100% pairs

- `pair-fit.png`
- `pair-100-p1-top.png`
- `pair-100-p1-bottom.png`

run date (Manila): 2026-12-12

## What the pictures show

pair-1600wp-fit.png and pair-1600wp-100-top.png put the web view left, canvas right, same scale. crops/split-item8.png and crops/split-item9.png are 400% with the web view beside the canvas at the same scale and width. In Item 8 the long withholding-agent name is two lines in both renderings, with the break before `INCORPORATED METRO MANILA BRANCH`; in Item 9 the long registered address is two lines in both renderings, with the break before `QUEZON CITY METRO MANILA PHILIPPINES`. The other crops/ pairs are 400% with the web view above and the canvas below, covering the period, sheets and tax-withheld boxes, the TIN and RDO combs, the amount fields including the negative amounts in items 14 and 16, and the schedule heading/TIN row. Every digit, tick, separator, decimal point, line break and minus sign matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value is cut at its box in either rendering.
