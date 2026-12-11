driver: gpui-agent-cli 0.5.0

# #1191 — BIR Form 1601-EQ print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `b3a0f988847e36b0f0e686e512a4c3307cf73711` (`feat/canvas-1601eq`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1601eq-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1601eq-suite` | `b3a0f988` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `b3a0f988` | 2/2 pass |


## macOS notes

- **No before bottom/page-2 web pictures on macOS**: the HTML preview is a WKWebView here and its `print-sheet` node is not scrollable through the driver; the before-suite picks the committed `canvas-1601eq-sheet-macos-web.json` through the entry's `"macos"` variant key and stops at the 100% top. The AFTER canvas path scrolls fine, so the bottom/p2 pictures exist without a web counterpart.
- **Fill portability**: `set-sheets` scrolls once to reach its target on macOS; both suite entries carry `"may_scroll": {"macos": ["set-sheets"]}` so Linux keeps its no-scroll strictness.
- p716-suite ran on feat/canvas-1600wp (identical parser content outside the form line and tests); see docs/proof/1189/macos/.

## What the pictures show

Inspected `pair-fit.png`, `pair-100-top.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year comb (Item 1), TIN comb with its slash separators (Item 6), RDO comb (Item 7), ZIP comb (Item 9A), the ATC table rows 13-18, and the amount combs of Items 20-31 including the negative Items 26 and 31 (-17345.67). Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page — the page heights match within 1 px, so there is no row-pitch compression) and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
