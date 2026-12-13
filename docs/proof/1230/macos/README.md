driver: gpui-agent-cli 0.5.0

# 2200T print preview on the native canvas — macOS proof (#1230)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (feat/nsh-print-preview base contained in the branch; recipe files copied in untracked and removed after)
- AFTER: `98169fdda3873ff45af9a82cb618d49037d7be93` (feat/canvas-2200t, including the parser closing-tag merge)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-2200t-before-suite | before | 3 pass |
| canvas-2200t-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

The branch was fetched immediately before the after build; its head was the parser-merge head above and did not move during the proof. `p716-suite` was run because that merge changes shared parser code. One portability fix is committed with this proof: the before-suite now points the sheet recipe at a macOS web variant that stops after the page-1 100% capture, because the macOS HTML preview cannot be scrolled through the driver. The shared sheet recipe is unchanged.

Every page appears in a 100% pair: `pair-100-p1.png`, `pair-100-p2.png` and `pair-100-p3.png`, web view left and canvas right at the same width. Page 1 and the fit pair use the macOS HTML-preview web view directly. On macOS that web view cannot be brought beyond page 1 at 100% through the driver, so the web side of pages 2 and 3 is the committed upstream Linux 100% web-view capture of the same sheet. `macos-webview-zoom40.png` is the macOS web view zoomed out through its own zoom control and corroborates the layout, though the three-page document is taller than the window and page 3 does not fully enter view.

## What the pictures show

`crops/p1-items16-24.png` is a 400% pair with the web view above and the canvas below, covering the payment rows including decimal-point cells and negative amounts. `crops/p2-schedule1-rates.png` compares the dense tobacco schedule rows. `crops/p3-schedule1-cont.png` is the required 400% crop on the last page and compares the schedule continuation, inspection-fee rows and amount columns. Every digit, tick, separator, decimal point and amount matches; the differences are paper/scroll positioning and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
