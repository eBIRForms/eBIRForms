driver: gpui-agent-cli 0.5.0

# 2552 print preview on the native canvas — macOS proof (#1210)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `2f2e92e6521bd78163478048d2d03804d5253be9` (today's web view, detached; the branch does not contain 91a317349; recipe files copied in untracked and removed after)
- AFTER: `8c1b64f511b3bdf212a0b079dff8474a72225c33` (feat/canvas-2552)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-2552-before-suite | before | 3 pass |
| canvas-2552-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there is no before-100-p2 here; the canvas after-100-p2 is unpaired.

## What the pictures show

pair-2552-fit.png and pair-2552-100-p1.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, one per boxed digit row: the date comb with slash separators, the three-digit sheets comb, the hyphen-separated TIN comb with the RDO comb, the ZIP comb, and the amount combs of items 13 to 25 with their decimal-point cells. In the negative amounts (items 19, 20, 25) the minus sign sits in the comb cell before the first digit exactly as in the web view. Every digit, tick, separator and decimal point matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
