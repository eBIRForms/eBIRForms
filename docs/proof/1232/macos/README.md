driver: gpui-agent-cli 0.5.0

# 2550Q print preview on the native canvas — macOS proof (#1232)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (feat/nsh-print-preview base contained in the branch; recipe files copied in untracked and removed after)
- AFTER: `33a4cee3d71c9bdccf0cd7ccda4c216bfedbdfef` (feat/canvas-2550q)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-2550q-before-suite | before | 3 pass |
| canvas-2550q-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

One recipe addition: `canvas-2550q-fill-macos.json` is the macOS variant of the shared fill. Item 44 sits below the mounted window of the virtualized form list on macOS; the variant scrolls `form-scroll` once after Item 31 and then waits for Item 44. Both suites wire it with the existing `"macos"` target-variant key. Linux and Windows keep the original fill.

Both pages appear in 100% pairs: `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png` and `pair-100-p2-bottom.png`, web view left and canvas right at the same width. Page 1 top and the fit pair use the macOS HTML-preview web view directly. On macOS that web view cannot be brought deeper into the pages at 100% through the driver, so the web sides of the other pairs are the committed upstream Linux 100% web-view captures of the same sheet. `macos-webview-zoom40.png` is the macOS web view zoomed out through its own zoom control and shows both pages.

## What the pictures show

The 400% crops in `crops/` have the web view above and the canvas below: the page-1 header/background combs, the Part II amount rows, the page-2 sales/output-tax rows and the page-2 purchases/input-tax rows. The filled values 2,500,000.00, 300,000.00, 1,000,000.00, 120,000.00 and 180,000.00 sit in the same comb cells in both renderings. Every digit, tick, separator, decimal point, checkbox and amount matches; the differences are paper/scroll positioning and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
