driver: gpui-agent-cli 0.5.0

# 1601C print preview on the native canvas — macOS proof (#1220)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the moved feat/nsh-print-preview base; the branch contains it; recipe files copied in untracked and removed after)
- AFTER: `6de0cca990bdc1bcbf72a2d37fa8c73e978130d6` (feat/canvas-1601c)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1601c-before-suite | before | 3 pass |
| canvas-1601c-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | not rerun: app code differs from 1701A only in the form list line and tests |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there are no before bottom or page-2 pictures here; the canvas bottom and page-2 pictures are unpaired.

## What the pictures show

pair-1601c-fit.png and pair-1601c-100-p1-top.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below. The crops cover the month, sheets and ATC boxes, slash-separated TIN and RDO combs, name/address/ZIP rows, and the compensation, tax-remittance and penalty amount combs in items 14 to 36 including decimal-point cells. Every digit, tick, separator, decimal point and amount matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
