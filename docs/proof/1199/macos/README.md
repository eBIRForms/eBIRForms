driver: gpui-agent-cli 0.5.0

# #1199 — BIR Form 1604-E print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `91f3a9578644129d8c9113b3de05a241a1441d69` (`feat/canvas-1604e`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1604e-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1604e-suite` | `91f3a957` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `91f3a957` | 2/2 pass |
| `p716-suite` | `91f3a957` | 5/5 pass |


## macOS notes

- **No before bottom/page-2 web pictures on macOS**: the HTML preview is a WKWebView here and its `print-sheet` node is not scrollable through the driver; the before-suite picks the committed `canvas-1604e-sheet-macos-web.json` through the entry's `"macos"` variant key and stops at the 100% top. The AFTER canvas path scrolls fine, so the bottom/p2 pictures exist without a web counterpart.
- The fill needed no `may_scroll` entries on macOS for this form.
- p716-suite ran on this branch per the batch order (its parser differs from the word-spacing branch family).

## What the pictures show

Inspected `pair-fit.png`, `pair-100-top.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year comb (Item 1), sheets comb (Item 3), TIN comb with its slash separators (Item 4), RDO comb (Item 5), ZIP comb (Item 7A), the Schedule 1 quarter rows with their amounts (123,456.78 / 5,432.10 / 128,888.88 and the totals) and the Schedule 2 month rows. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page) and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
