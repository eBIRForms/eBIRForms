driver: gpui-agent-cli 0.5.0

# #1198 — BIR Form 1702Q print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `4d569cd3eed65703b0f4d2ee708526719e89dc30` (`feat/canvas-1702q`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1702q-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1702q-suite` | `4d569cd3` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `4d569cd3` | 2/2 pass |
| `p716-suite` | `4d569cd3` | 5/5 pass |

## macOS notes

- **No before bottom/page-2 web pictures on macOS**: the HTML preview is a WKWebView here and its `print-sheet` node is not scrollable through the driver; the before-suite picks the committed `canvas-1702q-sheet-macos-web.json` through the entry's `"macos"` variant key. The AFTER canvas path scrolls fine, so the bottom/p2 pictures exist without a web counterpart.
- The fill needed no `may_scroll` entries on macOS for this form.
- p716 ran on this branch per the batch order.

## What the pictures show

Inspected `pair-fit.png`, `pair-100-top.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year-ended comb (Item 2), TIN comb with its hyphen separators (Item 6), RDO comb (Item 7), ZIP comb (Item 9A), the amount combs of Items 14-25 and the attachments comb (Item 26). Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page) and glyph anti-aliasing. No field value in this form takes more than one line or is cut at its box, in either rendering.
