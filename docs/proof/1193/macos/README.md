driver: gpui-agent-cli 0.5.0

# #1193 — BIR Form 2000-OT print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `24f53526281bb6ee3b3e08cd4d6bbbb3c88d0bf2` (`feat/canvas-2000ot`, native Canvas preview, merges the field-lines change of #1202)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-2000ot-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2000ot-suite` | `24f53526` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `24f53526` | 2/2 pass |
| `p716-suite` | `24f53526` | 5/5 pass |

## macOS notes

- **Re-proof at the field-lines head**: all after pictures, pairs and crops refreshed. `crops/split-sched1b-stock-side.png` is the Schedule 1.B row 1 column (a) proof, web view beside canvas at the same scale and width: "NORTHERN LUZON INDUSTRIAL HOLDINGS" / "CORPORATION" sits in two lines as in the web view.
- **The split box is on page 2**, which the macOS web view cannot reach: the WKWebView `print-sheet` node is not scrollable through the driver, so the before pictures cover page 1 only. Two web-view evidences: (1) the web side of the split crop is the committed upstream web-view capture at 100% (`docs/proof/1193/before-100-p2.png`, Linux runner, same sheet HTML/CSS at the same scale), and (2) `crops/sched1b-stock-macos-webview-zoom40.png` is this machine's own macOS web view zoomed out to 40% through the preview's zoom-out button so page 2 enters the viewport — noisy (the WKWebView fractional zoom renders fonts larger than the scaled layout, so neighbouring lines overlap), but it independently shows the value in two lines with "CORPORATION" opening line 2 on macOS. Both agree with the canvas: same break, same placement.
- **No `may_scroll` entries or fill variants were needed**: the branch's fill recipe no longer double-clicks the schedule row editor, and no branch in this batch carries a `fill-macos` variant file.

## What the pictures show

Inspected the pair pictures and every crop pair in `crops/` (web view above, canvas below, 400%): the date comb (Item 1), ATC boxes (Item 3), sheets comb (Item 4), TIN comb (Item 5), RDO comb (Item 6), ZIP comb (Item 8A), contact comb (Item 9), the amount combs of Items 14-21 including the negative Item 19 and the decimal-point cells, and the Part III detail combs. Every digit, comb tick, decimal point and separator matches the web-view reference. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant down the page) and glyph anti-aliasing. The only multi-line field value in this form is the Schedule 1.B stock name, proven in the split crop; the Item 11A lettercomb value fits its cells in one row in both renderings. No field value is cut at its box in either rendering.
