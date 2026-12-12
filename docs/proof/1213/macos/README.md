driver: gpui-agent-cli 0.5.0

# 2550M print preview on the native canvas — macOS proof (#1213)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `2f2e92e6521bd78163478048d2d03804d5253be9` (today's web view, detached; the branch does not contain 91a317349; recipe files copied in untracked and removed after)
- AFTER: `5cecc5e9f7c6a94c4bc57437b92bebb453f29650` (feat/canvas-2550m)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-2550m-before-suite | before | 3 pass |
| canvas-2550m-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there is no before-100-p2 here; the canvas after-100-p2 is unpaired.

## What the pictures show

pair-2550m-fit.png and pair-2550m-100-p1.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, covering the boxed digit rows, combs, decimal-point cells and amount fields shown on page 1. In the plain amount columns, the right edges of the amounts align with the web view at 400%, including 1,234,567.89, 1,481,481.45 and each 148,148.15 total. Every digit, tick, separator and decimal point matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
