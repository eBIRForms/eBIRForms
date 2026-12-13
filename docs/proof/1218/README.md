# BIR Form 1701MS — NSH Canvas Proof (PR #1218)

- **Form**: BIR Form 1701MS (`1701ms-2024`, 2 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1701ms-before-suite`: 3/3 pass (HTML baseline)
  - `canvas-1701ms-suite`: 4/4 pass (Canvas sheet + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Mixed Income + 8% IT Rate (`II016`), Part IV.A Item 1 `1,500,000`, Item 2 `250,000`, Item 3 `1,250,000`, Item 4 `215,000`; Part V Item 1 `100,000`; Part II Item 22/23 `215,000`, Item 24 `100,000`, Item 25/27/29/30 `115,000`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202).
- Item 8 Taxpayer's Name (`frm1701MS:txtTaxpayerNo8a`, `p1c29`, `191.55 pt x 29.21 pt`): filled with `JUANA SANTOS GENERAL MERCHANDISE TRADING CORPORATION`. Both HTML and Canvas wrap the value identically onto two lines (`JUANA SANTOS GENERAL MERCHANDISE` / `TRADING CORPORATION`) at the box's own type size with zero clipping (`crop-split-item8.png`).

## Side-by-side pairs & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`
- `crop-split-item8.png`, `crop-1-p1-header.png`, `crop-2-p1-item18.png`, `crop-3-p1-part2.png`, `crop-4-p2-part4a.png` — every digit, comb tick, separator, checkbox, and caption matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1218`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/928c12fc3032edf8590fda51a9499e6912f142f4/canvas-1701ms-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/928c12fc3032edf8590fda51a9499e6912f142f4/canvas-1701ms-tour.mp4)
