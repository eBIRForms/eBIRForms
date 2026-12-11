driver: gpui-agent-cli 0.5.0

# #1182 — BIR Form 0619-F print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `13b3679d6ba8efcb4a83c0438629c35adbd8d166` (`feat/canvas-0619f`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-0619f-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-0619f-suite` | `13b3679d` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `13b3679d` | 2/2 pass |
| `p716-suite` | `13b3679d` | 5/5 pass |

## macOS notes

- **No `before-100-p1-bottom.png` on macOS**: the HTML preview is a WKWebView here, and its `print-sheet` node is not scrollable through the driver (`scroll-p1-bottom` fails with "node is not scrollable"). The before-suite picks `canvas-0619f-sheet-macos-web.json` through the suite entry's `"macos"` variant key; Linux and Windows keep the full recipe. The AFTER canvas path scrolls fine on macOS, so `after-100-p1-bottom.png` exists.
- The fill needed no `may_scroll` entries on macOS for this form.

## What the pictures show

Inspected `pair-fit.png`, `pair-100-p1-top.png` and every crop pair in `crops/` (web above, canvas below, 400%): TIN comb (Item 6), RDO comb (Item 7), month and due-date digit combs (Items 1-2), tax-type code WB (Item 5), ZIP (Item 9A), contact-number comb (Item 10), the ATC cells WMF10/WMF20, every amount row 13-19 and the Part III combs. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the ~1-2 px vertical paper offset between the two paths, slightly tighter row pitch on the canvas deep in the sheet, and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
