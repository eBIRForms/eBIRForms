driver: gpui-agent-cli 0.5.0

# 1706 print preview on the native canvas — macOS proof (#1206)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `2f2e92e6521bd78163478048d2d03804d5253be9` (today's web view, detached; the branch's recipe files copied in untracked and removed after)
- AFTER: `9a4b4295c0a2172fa9ad99c3c29b62f1e2b9269c` (feat/canvas-1706)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1706-before-suite | before | 3 pass |
| canvas-1706-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions: the fill types every field without scrolling on macOS; the before-suite's sheet entry already carries the committed `macos` variant (`canvas-1706-sheet-macos-web.json`), which stops after the 100% top picture because the HTML-preview web view is not scrollable through the driver on macOS. There is no before-100-p2 on macOS; the canvas after-100-p2 is unpaired. Fit width and 100% top compare in both.

## What the pictures show

pair-1706-fit.png and pair-1706-100-p1.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, one per boxed digit row: the date comb with its slash separators, the sheets comb, the RDO comb, the amount combs of items 12 to 18 with their decimal-point cells (3456789.91, the bold 6.0% rate cell, 207407.39, 12345.67, 195061.72), and the empty Part III payment combs. Every digit, tick, separator and decimal point sits as in the web view; the differences are the paper's uniform vertical offset of about 7-8 px (constant top to bottom) and anti-aliasing. 1706 has no editable tall box, and no field value takes more than one line or is cut at its box in either rendering.
