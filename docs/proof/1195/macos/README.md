driver: gpui-agent-cli 0.5.0

# #1195 — BIR Form 1707-A print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `010d4ce33f11cb621ffed46209b04fa4adeab780` (`feat/canvas-1707a`, native Canvas preview, merges the field-lines change of #1202)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1707a-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1707a-suite` | `010d4ce3` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `010d4ce3` | 2/2 pass |
| `p716-suite` | `010d4ce3` | 5/5 pass |

## macOS notes

- **Re-proof at the field-lines head**: all after pictures, pairs and crops refreshed. `crops/split-sched1-stock-side.png` is the Schedule 1 row 1 column (B) proof, web view beside canvas at the same scale and width: "PHILIPPINE NATIONAL INDUSTRIAL AND REALTY HOLDINGS" / "CORPORATION" sits in two lines as in the web view.
- **The split box is on page 2**, which the macOS web view cannot reach: the WKWebView `print-sheet` node is not scrollable through the driver, so the before pictures cover page 1 only. Two web-view evidences: (1) the web side of the split crop is the committed upstream web-view capture at 100% (`docs/proof/1195/before-100-p2.png`, Linux runner, same sheet HTML/CSS at the same scale), and (2) `crops/sched1-stock-macos-webview-zoom40.png` is this machine's own macOS web view zoomed out to 40% through the preview's zoom-out button so page 2 enters the viewport — noisy (the WKWebView fractional zoom renders fonts larger than the scaled layout, so neighbouring lines overlap), but it independently shows the value in two lines with "CORPORATION" opening line 2 on macOS. Both agree with the canvas: same break, same placement.
- No `may_scroll` entries or fill variants were needed on macOS for this form.

## What the pictures show

Inspected the pair pictures and every crop pair in `crops/` (web view above, canvas below, 400%): the year-ended comb (Item 2), sheets comb (Item 4), ATC boxes (Item 5), TIN comb with hyphen separators (Item 6), RDO comb (Item 7), ZIP comb (Item 9A), contact comb (Item 10), and the amount combs of Items 13-21 including decimal-point cells. Every digit, comb tick, decimal point and separator matches the web-view reference. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant down the page) and glyph anti-aliasing. The Schedule 1 stock name is the only multi-line field value, proven in the split crop; the declaration paragraph justifies flush right in both renderings (proved in the previous round, unchanged code), and no other value wraps or is cut at its box.
