driver: gpui-agent-cli 0.5.0

# 1700 print preview on the native canvas — macOS proof (#1211)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `2f2e92e6521bd78163478048d2d03804d5253be9` (today's web view, detached; the branch does not contain 91a317349; recipe files copied in untracked and removed after)
- AFTER: `8642469cafc837b7311ff54d7719186888054d89` (feat/canvas-1700)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1700-before-suite | before | 3 pass |
| canvas-1700-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there are no before bottom or page-2 pictures here; the canvas bottom and page-2 pictures are unpaired.

## What the pictures show

pair-1700-fit.png and pair-1700-100-top.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, covering the boxed digit rows, combs, decimal-point cells and amount fields shown on page 1. The plain amount values in items 26 to 36, including 305,000, 165,000, 140,000, 35,000, 11,046.58, 20,000, 66,047 and 206,047, sit as in the web view. Every digit, tick, separator and decimal point matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
