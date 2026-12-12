driver: gpui-agent-cli 0.5.0

# 1600WP print preview on the native canvas — macOS proof (#1189)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349` (the moved feat/nsh-print-preview base; the branch contains it; recipe files copied in untracked and removed after)
- AFTER: `c09746ab0ea285c258055d958f618e6007550b39` (feat/canvas-1600wp)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1600wp-before-suite | before | 3 pass |
| canvas-1600wp-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there is no before bottom picture here; the canvas bottom picture is unpaired.

## What the pictures show

pair-1600wp-fit.png and pair-1600wp-100-top.png put the web view left, canvas right, same scale. crops/split-item8.png and crops/split-item9.png are 400% with the web view beside the canvas at the same scale and width. In Item 8 the long withholding-agent name is two lines in both renderings, with the break before `INCORPORATED METRO MANILA BRANCH`; in Item 9 the long registered address is two lines in both renderings, with the break before `QUEZON CITY METRO MANILA PHILIPPINES`. The other crops/ pairs are 400% with the web view above and the canvas below, covering the period, sheets and tax-withheld boxes, the TIN and RDO combs, the amount fields including the negative amounts in items 14 and 16, and the schedule heading/TIN row. Every digit, tick, separator, decimal point, line break and minus sign matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value is cut at its box in either rendering.
