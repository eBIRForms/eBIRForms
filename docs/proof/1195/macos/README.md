driver: gpui-agent-cli 0.5.0

# #1195 — BIR Form 1707-A print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `2e71a9bc9e77fefefa2bcd51d0f0c7ff2c071caf` (`feat/canvas-1707a`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1707a-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1707a-suite` | `2e71a9bc` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `2e71a9bc` | 2/2 pass |
| `p716-suite` | `2e71a9bc` | 5/5 pass |


## macOS notes

- **No before bottom/page-2 web pictures on macOS**: the HTML preview is a WKWebView here and its `print-sheet` node is not scrollable through the driver; the before-suite picks the committed `canvas-1707a-sheet-macos-web.json` through the entry's `"macos"` variant key and stops at the 100% top. The AFTER canvas path scrolls fine, so the bottom/p2 pictures exist without a web counterpart.
- **Fill portability**: `atc-ind` scrolls once to reach its target on macOS; both suite entries carry `"may_scroll": {"macos": ["atc-ind"]}` (a minimal five-line insertion per file) so Linux keeps its no-scroll strictness.
- p716-suite ran on this branch per the batch order (it merges the word-spacing parser branch).

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year-ended comb (Item 2), sheets comb (Item 4), TIN comb with its hyphen separators (Item 6), RDO comb (Item 7), ZIP comb (Item 9A), the contact-number comb (Item 10), and the amount combs of Items 13-21 including the 15% rate cell. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page) and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks. The declaration paragraph was compared line by line: the canvas justifies exactly like the web view — every full line ends flush at the same right edge with the same word spacing, and the last line ends mid-line in both.
