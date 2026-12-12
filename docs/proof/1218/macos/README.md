driver: gpui-agent-cli 0.5.0

# 1701MS print preview on the native canvas — macOS proof (#1218)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the moved feat/nsh-print-preview base; the branch contains it; recipe files copied in untracked and removed after)
- AFTER: `fb485369a8df29b2f602d3435ebeddc57aa2d9ef` (feat/canvas-1701ms)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1701ms-before-suite | before | 3 pass |
| canvas-1701ms-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | not rerun: app code differs from 1701A only in the form list line and tests |

Recipe addition carried in this commit: `set-src` is added to the fill entry's existing `may_scroll` list in the before and after suite entries. On macOS the fill reaches that field by one intended scroll. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there are no before bottom or page-2 pictures here; the canvas bottom and page-2 pictures are unpaired.

## What the pictures show

pair-1701ms-fit.png and pair-1701ms-100-top.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, except the named side-by-side crop. crops/split-item8.png puts Item 8 beside the canvas at 400%, same scale and width: `JUANA SANTOS GENERAL MERCHANDISE` / `TRADING CORPORATION` is two lines in both renderings, with the same break and placement. Every digit, tick, separator, decimal point and amount matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value is cut at its box in either rendering.
