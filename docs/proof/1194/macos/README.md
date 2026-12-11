driver: gpui-agent-cli 0.5.0

# #1194 — BIR Form 1600-PT print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `32cb8e44906bef0aa69320b46913b14d7fa9bc85` (`feat/canvas-1600pt`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1600pt-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1600pt-suite` | `32cb8e44` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `32cb8e44` | 2/2 pass |


## macOS notes

- **No before bottom/page-2 web pictures on macOS**: the HTML preview is a WKWebView here and its `print-sheet` node is not scrollable through the driver; the before-suite picks the committed `canvas-1600pt-sheet-macos-web.json` through the entry's `"macos"` variant key and stops at the 100% top. The AFTER canvas path scrolls fine, so the bottom/p2 pictures exist without a web counterpart.
- The fill needed no `may_scroll` entries on macOS for this form.
- p716-suite ran on feat/canvas-1600wp (identical parser content outside the form line and tests); see docs/proof/1189/macos/.

## What the pictures show

Inspected `pair-fit.png`, `pair-100-top.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the period combs (Item 1, From and To), the sheets comb (Item 3), the TIN comb (Item 5), RDO comb (Item 6), ZIP comb (Item 10), the amounts of Items 12-16 including the negative Items 14 and 16 (-12,345.67), the schedule withholding-agent TIN comb and its totals column, and the Part III row-18 combs. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page — the page heights match within 1 px, so there is no row-pitch compression) and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
