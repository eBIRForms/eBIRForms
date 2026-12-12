driver: gpui-agent-cli 0.5.0

# 1701A print preview on the native canvas — macOS proof (#1217)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the moved feat/nsh-print-preview base; the branch contains it; recipe files copied in untracked and removed after)
- AFTER: `bf3e1c33f265472ae13d43ca5644a36347d62093` (feat/canvas-1701a)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1701a-before-suite | before | 3 pass |
| canvas-1701a-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there are no before bottom or page-2 pictures here; the canvas bottom and page-2 pictures are unpaired.

## What the pictures show

pair-1701a-fit.png and pair-1701a-100-top.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, except the named side-by-side crop. crops/item41-longest.png puts the longest capped text box beside the canvas at 400%: `COMMERCIAL WAREHOUSE MANAGEMENT MACHINERY SHOWROOM` is one line in both and is not cut. Because that box is on page 2 and the macOS HTML preview is not scrollable through the driver, the web side of that crop uses the branch's committed upstream Linux 100% web-view capture, at the same scale and width. Every digit, tick, separator, decimal point and amount matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value is cut at its box in either rendering.
