driver: gpui-agent-cli 0.5.0

# #1193 — BIR Form 2000-OT print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `5995fdb086f09130baca9b57ea7954c00bd01577` (`feat/canvas-2000ot`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-2000ot-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2000ot-suite` | `5995fdb0` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `5995fdb0` | 2/2 pass |
| `p716-suite` | `5995fdb0` | 5/5 pass |

## macOS notes

- **No before page-2 web picture on macOS**: the HTML preview is a WKWebView here and its `print-sheet` node is not scrollable through the driver; the before-suite picks the already-committed `canvas-2000ot-sheet-macos-web.json` through the entry's `"macos"` variant key and stops at page 1. The AFTER canvas path scrolls fine, so `after-100-p2.png` exists without a web counterpart.
- The fill needed no `may_scroll` entries on macOS for this form.

## What the pictures show

Inspected `pair-fit.png`, `pair-100.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the transaction-date comb (Item 1), sheets comb (Item 4), TIN comb (Item 5), RDO comb (Item 6), contact-number comb (Item 9), ZIP comb (Item 8A), the other party's TIN comb (Item 11B) and the amount combs of Items 17-21 including the negative Item 19 (-12345.67). Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the ~1-2 px vertical paper offset between the two paths and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
