driver: gpui-agent-cli 0.5.0

# 1702RT print preview on the native canvas — macOS proof (#1225)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (feat/nsh-print-preview base contained in the branch; recipe files copied in untracked and removed after)
- AFTER: `80f204004569034e1b7d1af99188d8e5b69da471` (feat/canvas-1702rt)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1702rt-before-suite | before | 3 pass |
| canvas-1702rt-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

The first before run stopped at `set-osd` because the step scrolled once on macOS. Both suite files carry one minimal macOS-only `may_scroll` entry for `set-osd`; all results above are with that recipe entry. Every page of this four-page form appears in at least one 100% pair: `pair-100-p1-top.png` through `pair-100-p4-bottom.png`, web view left and canvas right at the same width. Page 1 top and the fit pair use the macOS HTML-preview web view directly. On macOS the HTML-preview web view cannot be brought to the lower part of page 1 or to pages 2-4 at 100% through the driver, so the web side of those pairs is the committed upstream Linux 100% web-view capture of the same sheet. `macos-webview-zoom40.png` is the macOS web view zoomed out through its own zoom control as corroboration; at 40% it shows pages 1 and 2 and the top of page 3, but the four-page document is taller than the window.

## What the pictures show

The crops/ pairs are 400% with the web view above and the canvas below. They cover the page-1 header combs and checkboxes, items 14 to 21, the page-2 computation in items 27 to 43 including the 30% rate cell, and Schedule III/IIIA on the last page (`p4-sched3.png`). Every digit, tick, separator, decimal point and amount matches; the differences are paper/scroll positioning and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
