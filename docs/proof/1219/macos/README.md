driver: gpui-agent-cli 0.5.0

# 0619E print preview on the native canvas — macOS proof (#1219)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (the moved feat/nsh-print-preview base; the branch contains it; recipe files copied in untracked and removed after)
- AFTER: `08c1ad4ea4bba2dc67243b2135fdab64c02ba72f` (feat/canvas-0619e)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-0619e-before-suite | before | 3 pass |
| canvas-0619e-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | not rerun: app code differs from 1701A only in the form list line and tests |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there is no before bottom picture here; the canvas bottom picture is unpaired.

## What the pictures show

pair-0619e-fit.png and pair-0619e-100-top.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below. The crops cover the month and due-date combs, ATC and tax type code, hyphen-separated TIN and RDO combs, name/address/ZIP rows, and the amount combs in items 14 to 18 including decimal-point cells. Every digit, tick, separator, decimal point and amount matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
