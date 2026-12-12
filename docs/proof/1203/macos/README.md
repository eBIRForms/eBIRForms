driver: gpui-agent-cli 0.5.0

# #1203 — BIR Form 1604-F print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `55c5d03e781b6d720507708bf2b5d0f3bf809239` (`feat/canvas-1604f`, native Canvas preview, merges the field-lines change of #1202)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1604f-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1604f-suite` | `55c5d03e` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `55c5d03e` | 2/2 pass |
| `p716-suite` | `55c5d03e` | 5/5 pass |

## macOS notes

- **New form, first proof.** `crops/split-sched1-tra-side.png` is the Schedule 1 first-quarter TRA/eROR/eAR Number proof, web view beside canvas at the same scale and width: "EROR 2026-0012345678" / "QUEZON CITY" sits in two lines as in the web view.
- The box is on page 1 within the 100% viewport, so the web side is a straight before-shot crop.
- **No before bottom/page-2 web pictures on macOS**: the HTML preview is a WKWebView whose `print-sheet` node is not scrollable through the driver; the before-suite uses the committed `canvas-1604f-sheet-macos-web.json` variant. The AFTER canvas path scrolls fine, so `after-100-bottom.png` and `after-100-p2-top.png` exist without web counterparts.
- No `may_scroll` entries or fill variants were needed on macOS for this form.

## What the pictures show

Inspected the pair pictures and every crop pair in `crops/` (web view above, canvas below, 400%): the year comb (Item 1), sheets comb (Item 3), TIN comb with slash separators (Item 4), RDO comb (Item 5), ZIP comb (Item 7A), and the Schedule 1-3 quarter rows with their text amounts and the TRA/eROR number boxes. Every digit, comb tick, decimal point and separator matches the web-view reference. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant down the page) and glyph anti-aliasing. The Schedule 1 TRA box is the only multi-line field value, proven in the split crop; no other value wraps or is cut at its box in either rendering.
