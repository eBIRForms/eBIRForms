driver: gpui-agent-cli 0.5.0

# 1606 print preview on the native canvas — macOS proof (#1215)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349` (the moved feat/nsh-print-preview base; the branch contains it; recipe files copied in untracked and removed after)
- AFTER: `3f9de5076fd93c80ced5ce10b82fd5b4e553653a` (feat/canvas-1606)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1606-before-suite | before | 3 pass |
| canvas-1606-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there are no before bottom or page-2 pictures here; the canvas bottom and page-2 pictures are unpaired.

## What the pictures show

pair-1606-fit.png and pair-1606-100-top.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, covering the boxed digit rows, combs, decimal-point cells and amount fields shown on page 1. The date comb 12/12/2026, sheets comb 02, buyer TIN 000-123-453-00000 and amount combs 500000/300000/250000 match the web view. Every digit, tick, separator and decimal point matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
