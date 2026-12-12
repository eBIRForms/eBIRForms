driver: gpui-agent-cli 0.5.0

# 1602Q print preview on the native canvas — macOS proof (#1224)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (feat/nsh-print-preview base contained in the branch; recipe files copied in untracked and removed after)
- AFTER: `cbae9dd6d019fbcf8a60bab95b12e6a0b7073917` (feat/canvas-1602q)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1602q-before-suite | before | 3 pass |
| canvas-1602q-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | not rerun: app code differs from 1702EX only in the form list line and tests |

No recipe additions. Every page of this three-page form appears in at least one 100% pair: `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`, `pair-100-p2-bottom.png`, `pair-100-p3-top.png` and `pair-100-p3-bottom.png`, web view left and canvas right at the same width. Page 1 top and the fit pair use the macOS HTML-preview web view directly. On macOS the HTML-preview web view cannot be brought to the lower part of page 1 or to pages 2-3 at 100% through the driver, so the web side of those pairs is the committed upstream Linux 100% web-view capture of the same sheet. `macos-webview-zoom40.png` is the macOS web view zoomed out through its own zoom control as corroboration that the same later pages are present there; at that zoom the whole three-page document does not fit in the window, but pages 1-2 and the top of page 3 are visible.

## What the pictures show

The crops/ pairs are 400% with the web view above and the canvas below. They cover the header combs and checkboxes, taxpayer identity rows, and the amount combs on pages 1 and 2 including decimal-point cells. The last-page crop is `p3-header-tin-name.png`, covering the TIN and withholding-agent name on the otherwise blank page 3. Every digit, tick, separator, decimal point and amount matches; the differences are paper/scroll positioning and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
