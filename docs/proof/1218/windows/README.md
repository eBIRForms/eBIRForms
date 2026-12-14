driver: gpui-agent-cli 0.5.0

# 1701MS print preview on the native canvas — Windows proof (#1218)

System: Windows Server 2022 (x86_64), gpui-agent-cli 0.5.0, window 1150x750, demo taxpayer only.
run date (Manila): 2026-12-12 (start and end of run; the date did not change during the run)

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the feat/nsh-print-preview base; the branch contains it; recipe files copied in untracked and removed after)
- AFTER: `f447f6471257a2ec0fd0a71baf230a93be91ccc3` (feat/canvas-1701ms)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1701ms-before-suite | before | 3 pass |
| canvas-1701ms-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

## What the pictures show

pair-fit.png and pair-100-p1-top/p1-bottom/p2-top.png put the web view left, canvas right, same scale and width, every page of the form. The crops/ pairs are 400% with the web view above and the canvas below, except the named side-by-side crop. crop-split-item8.png puts the Item 8 box beside the canvas at 400%, same scale and width: `JUANA SANTOS GENERAL MERCHANDISE` / `TRADING CORPORATION` is two lines in both renderings, with the same break and placement. crops/crop-3-p1-part2.png covers the Part II amounts rows 20-27 (`215,000` / `100,000` / `115,000`) and crops/crop-4-p2-part4a.png the page-2 Part IV amounts (`1,500,000` / `250,000` / `1,250,000` / `215,000`): every digit, comb tick, separator, decimal point and amount matches; the only differences are the paper's small uniform vertical offset and anti-aliasing. No field value is cut or wrapped differently at its box in either rendering.

run date (Manila): 2026-12-12
