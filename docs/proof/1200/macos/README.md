driver: gpui-agent-cli 0.5.0

# #1200 — BIR Form 1707 print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `ceb7b5080c63d5c4c03fc3b2c3c5ebf14dff0e9a` (`feat/canvas-1707`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1707-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1707-suite` | `ceb7b508` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `ceb7b508` | 2/2 pass |


## macOS notes

- **No before bottom/page-2 web pictures on macOS**: the HTML preview is a WKWebView here and its `print-sheet` node is not scrollable through the driver; the before-suite picks the committed `canvas-1707-sheet-macos-web.json` through the entry's `"macos"` variant key and stops at the 100% top. The AFTER canvas path scrolls fine, so the bottom/p2 pictures exist without a web counterpart.
- The fill needed no `may_scroll` entries on macOS for this form.
- p716-suite ran on feat/canvas-1707a: this branch differs from it only in its CANVAS_FORMS line and tests (every sheetdoc.rs hunk is inside `mod tests`; print.rs shows no non-test changes beyond the form names; nsh/screens unchanged).

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the transaction-date comb (Item 1), sheets comb (Item 4), RDO comb (Item 5), and the amount combs of Items 10-19 including the 15% rate cell. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page) and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks. The declaration paragraph was compared line by line: the canvas justifies exactly like the web view — every full line ends flush at the same right edge with the same word spacing, and the last line ends mid-line in both.
