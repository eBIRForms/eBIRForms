driver: gpui-agent-cli 0.5.0

# 1702MX print preview on the native canvas — macOS proof (#1229)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (feat/nsh-print-preview base contained in the branch; recipe files copied in untracked and removed after)
- AFTER: `b87fc9cde7a078c2038068d39060aa64d9dbe58c` (feat/canvas-1702mx)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1702mx-before-suite | before | 3 pass |
| canvas-1702mx-suite | after | 4 pass |
| p718-suite | after | 2 pass |

No recipe additions. Every page appears in a 100% pair, split into top and bottom positions: `pair-100-p1-top.png` through `pair-100-p4-bottom.png`, web view left and canvas right at the same width. Page 1 top and the fit pair use the macOS HTML-preview web view directly. On macOS that web view cannot be brought beyond the top of page 1 at 100% through the driver, so the web side of the other positions is the committed upstream Linux 100% web-view capture of the same sheet. `macos-webview-zoom40.png` is the macOS web view zoomed out through its own zoom control; it corroborates the layout, though the four-page document is taller than the window and page 4 does not fully enter view.

## What the pictures show

`crops/p1-header-part1.png` compares the year-ended comb, TIN/RDO/ZIP combs, checkboxes and name/address rows at 400%. `crops/p1-part2-items14-21.png` compares the payment amount combs. `crops/p2-sched2-amounts.png` compares the nonzero Schedule 2 amounts (`5,000,000`, `250,000`, `4,750,000`, `1,500,000` and `3,250,000`) and their right edges. `crops/p3-sched4.png` compares the tax-relief table. `crops/p4-sched8-nolco.png` is the required 400% crop on the last page and compares the NOLCO schedule rows and combs. Every digit, tick, separator, decimal point and amount matches; the differences are paper/scroll positioning and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
