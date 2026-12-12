driver: gpui-agent-cli 0.5.0

# 2200P print preview on the native canvas — macOS proof (#1226)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (feat/nsh-print-preview base contained in the branch; recipe files copied in untracked and removed after)
- AFTER: `34930e391e1c05af0700aada19eafecdd6e000be` (feat/canvas-2200p)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-2200p-before-suite | before | 3 pass |
| canvas-2200p-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |

No recipe additions. Both pages appear in a 100% pair: `pair-100-p1.png` and `pair-100-p2.png`, web view left and canvas right at the same width. Page 1 and the fit pair use the macOS HTML-preview web view directly. On macOS that web view cannot be brought to page 2 at 100% through the driver, so the web side of `pair-100-p2.png` is the committed upstream Linux 100% web-view capture of the same sheet. `macos-webview-zoom40.png` is the macOS web view zoomed out through its own zoom control and shows both pages.

## What the pictures show

`crops/p1-items16-24.png` is a 400% pair with the web view above and the canvas below, covering the payment rows including decimal-point cells and negative amounts. `crops/split-xp050-place.png` is the Schedule 1 XP050 Place of Removal box at 400%, web view beside canvas at the same scale and width: `BATAAN` / `PORT` is split onto two lines in both renderings with the same placement. Every digit, tick, separator, decimal point and amount matches; the differences are paper/scroll positioning and anti-aliasing. No other field value takes more than one line or is cut at its box in either rendering.
