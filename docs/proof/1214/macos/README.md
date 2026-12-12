driver: gpui-agent-cli 0.5.0

# 1601FQ print preview on the native canvas — macOS proof (#1214)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `2f2e92e6521bd78163478048d2d03804d5253be9` (today's web view, detached; the branch does not contain 91a317349; recipe files copied in untracked and removed after)
- AFTER: `5cc09fcaddc218d2925790a0ddd65736a66ef6a8` (feat/canvas-1601fq)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1601fq-before-suite | before | 3 pass |
| canvas-1601fq-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

Recipe addition carried in this commit: `may_scroll` for `set-sheets` on macOS in the before and after suite entries. On macOS the fill reaches that field by one intended scroll; Linux keeps the original no-scroll strictness. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there are no before bottom or page-2 pictures here; the canvas bottom and page-2 pictures are unpaired.

## What the pictures show

pair-1601fq-fit.png and pair-1601fq-100-top.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, covering the year, quarter and sheets boxes, the hyphen-separated TIN and RDO combs, the name, address and ZIP rows, the ATC/tax table and items 23 to 32. In the negative amounts in items 27 and 32, the minus sign sits in the comb cell before the first digit exactly as in the web view. Every digit, tick, separator and decimal point matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
