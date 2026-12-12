driver: gpui-agent-cli 0.5.0

# 1701 print preview on the native canvas — macOS proof (#1227)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (feat/nsh-print-preview base contained in the branch; recipe files copied in untracked and removed after)
- AFTER: `442decc3bd4d64d614e897aedc83a1b9b2031686` (feat/canvas-1701)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1701-before-suite | before | 3 pass |
| canvas-1701-suite | after | 4 pass |
| p718-suite | after | 2 pass |

No recipe additions. Every page appears in a 100% pair, split into top and bottom positions: `pair-100-p1-top.png` through `pair-100-p4-bottom.png`, web view left and canvas right at the same width. Page 1 top and the fit pair use the macOS HTML-preview web view directly. On macOS that web view cannot be brought beyond the top of page 1 at 100% through the driver, so the web side of the other positions is the committed upstream Linux 100% web-view capture of the same sheet. `macos-webview-zoom40.png` is the macOS web view zoomed out through its own zoom control; it corroborates the layout, though the four-page document is taller than the window and page 4 does not fully enter view.

## What the pictures show

`crops/p1-header-part1.png` compares the year, TIN, RDO, taxpayer type, ATC and name/address combs at 400%. `crops/p1-items22-32.png` compares the main payment rows and amount combs. `crops/p3-item17d-desc.png` compares the long `WAREHOUSE MAINTENANCE SERVICES` deduction description: it is one line and not cut in either rendering. `crops/p4-part6-summary.png` is the required 400% crop on the last page and compares the nonzero `240000` summary amounts. Every digit, tick, separator and amount matches; the differences are paper/scroll positioning and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
