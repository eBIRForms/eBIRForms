driver: gpui-agent-cli 0.5.0

# #1190 — BIR Form 1603Q print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `fc8f7d9483da5116f96b0e29bf6a1c7ab6e18f6d` (`feat/canvas-1603q`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1603q-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1603q-suite` | `fc8f7d94` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `fc8f7d94` | 2/2 pass |


## macOS notes

- **No before bottom/page-2 web pictures on macOS**: the HTML preview is a WKWebView here and its `print-sheet` node is not scrollable through the driver; the before-suite picks the committed `canvas-1603q-sheet-macos-web.json` through the entry's `"macos"` variant key and stops at the 100% top. The AFTER canvas path scrolls fine, so the bottom/p2 pictures exist without a web counterpart.
- The fill needed no `may_scroll` entries on macOS for this form.
- p716-suite ran on feat/canvas-1600wp (identical parser content outside the form line and tests); see docs/proof/1189/macos/.

## What the pictures show

Inspected `pair-fit.png`, `pair-100-top.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year comb (Item 1), TIN comb with its slash separators (Item 6), RDO comb (Item 7), ZIP comb (Item 9A) and the amount combs of Items 14-23 including their decimal-point cells. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page — the page heights match within 1 px, so there is no row-pitch compression) and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
