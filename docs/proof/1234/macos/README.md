driver: gpui-agent-cli 0.5.0

# 1701Q print preview on the native canvas — macOS proof (#1234)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 1200x800, demo taxpayer only.

- BEFORE: `91a317349fd00dead106a394676b11a7fd299ad9` (feat/nsh-print-preview base contained in the branch; recipe files copied in untracked and removed after)
- AFTER: `120fbe3410d5f83775e42d85d536e9b42e74b20f` (feat/canvas-1701q)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-1701q-before-suite | before | 3 pass |
| canvas-1701q-suite | after | 4 pass |
| p718-suite | after | 2 pass |
| p716-suite | after | 5 pass |
| p716-other-suite | after | 2 pass |

One recipe addition: `canvas-1701q-sheet-macos-web.json` is the macOS HTML-preview sheet variant. It stops after the page-1 100% capture because the macOS web view cannot be brought to page 2 at 100% through the driver; Linux and Windows keep the full sheet recipe.

`p716-other-suite` proves the overflowing-address fixture takes the HTML path on macOS: the Form guide control is absent, the document has a continuation page, and the info summary reads **“A4 · 3 pages · Folio sheet at 88%”**. The open popover in `p716-other-info.png` also shows **“Showing at 112%”** at that point in the recipe.

Both pages appear in 100% pairs: `pair-100-p1.png` and `pair-100-p2.png`, web view left and canvas right at the same width. Page 1 and the fit pair use the macOS HTML-preview web view directly. The web side of `pair-100-p2.png` is the upstream Linux 100% web-view capture embedded in the upstream proof pair. `macos-webview-zoom40.png` is the macOS web view zoomed out through its own zoom control and shows both pages.

## What the pictures show

`crops/p2-schedule1.png` is a 400% crop, web view beside canvas, covering the filled Schedule I amounts. The 1,234,567.88 sales/receipts, 234,567.89 cost of sales/services, 1,000,000 gross income and 150,000 itemized deductions match digit-for-digit, with the same positions and separators. The page-1 combs, checkboxes, amount rows and page-2 schedules otherwise match in placement and rendering.

One data dependency is visible in `pair-100-p2.png`: 1701Q computes penalties from the current date, and the upstream Linux reference was captured on a different day. Its Items 65/67/68 are one interest day ahead of this macOS run. That is not a rendering mismatch: `macos-webview-zoom40-sched4.png` (an enlarged crop of the macOS 40% web-view overview) shows the macOS HTML preview carrying the same 4,786 interest, 37,116 total penalties and 106,437 total amount as the macOS canvas. No field value takes more than one line or is cut at its box in either rendering.
