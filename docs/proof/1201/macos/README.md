driver: gpui-agent-cli 0.5.0

# #1201 — BIR Form 2200-C print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `e71fa5203be3a9c8fde46df6294558f995283889` (`feat/canvas-2200c`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-2200c-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2200c-suite` | `e71fa520` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `e71fa520` | 2/2 pass |
| `p716-suite` | `e71fa520` | 5/5 pass |

## macOS notes

- **No before page-2 web picture on macOS**: same WKWebView scroll limitation; the committed `canvas-2200c-sheet-macos-web.json` variant applies. The AFTER canvas `after-100-p2.png` exists without a web counterpart.
- The fill needed no `may_scroll` entries on macOS for this form.
- p716 ran on this branch: its sheetdoc.rs differs from 1702Q's beyond the form line and tests (a hunk inside `fn open_div`).

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the date comb with its slash separators (Item 1), the ATC comb (Item 3), TIN comb with its hyphen separators (Item 5), RDO comb (Item 6), ZIP comb (Item 8A) and the amount combs of Items 16-24 including their decimal-point cells. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page) and glyph anti-aliasing. No field value in this form takes more than one line or is cut at its box, in either rendering.
