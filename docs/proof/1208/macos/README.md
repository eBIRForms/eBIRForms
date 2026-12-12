driver: gpui-agent-cli 0.5.0

# 1800 print preview on the native canvas — macOS proof (#1208)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `2f2e92e6521bd78163478048d2d03804d5253be9` (today's web view, detached; the branch's recipe files copied in untracked and removed after)
- AFTER: `e16ed50bf7184e9436029842a8d2eb6335993574` (feat/canvas-1800)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1800-before-suite | before | 3 pass |
| canvas-1800-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions. The before-suite's sheet entry carries the committed `macos` variant, which stops after the 100% top picture: the HTML-preview web view is not scrollable through the driver on macOS, so there is no before-100-p2 here.

## What the pictures show

pair-1800-fit.png and pair-1800-100-p1.png put the web view left, canvas right, same scale. The crops/ pairs are 400% with the web view above and the canvas below, one per boxed digit row: the date comb, the sheets comb, the hyphen-separated TIN comb with the RDO comb, the ZIP and second RDO combs, the amount combs of items 14 to 20 with their decimal-point cells and the bold 6.0% rate cell, and the empty Part III payment combs. Every digit, tick, separator and decimal point matches; the differences are the paper's uniform vertical offset of about 7-8 px and anti-aliasing.

## Split box (Part IV Item 28, deduction description)

crops/split-deduction28-side.png: the long deduction value lies on two lines in the canvas — "MORTGAGE ENCUMBRANCE ASSUMED BY DONEE ON REAL PROPERTY LOCATED IN" / "QUEZON CITY METRO MANILA" — with the same break and placement as in the web view. The box is on page 2, which the macOS web view cannot be scrolled to through the driver, so — as in batch 6 — the web-view side of the pair is the committed upstream Linux 100% capture of the same sheet HTML at the same scale, and a macOS web-view capture zoomed out to 40% (the preview's own zoom-out button, driven through the recipe) is committed alongside as corroboration in crops/split-deduction28-macos-webview-zoom40.png: it independently shows the same two-line break, noisier because fractional zoom overlaps neighbouring lines.
