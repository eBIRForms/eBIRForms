# BIR Form 1702RT — NSH Canvas Proof (PR #1225)

- **Form**: BIR Form 1702RT (`1702rt-2018c`, 4 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1702rt-before-suite`: 3/3 pass (HTML baseline, all 4 pages)
  - `canvas-1702rt-suite`: 4/4 pass (Canvas sheet covering all 4 pages + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Part IV Item 27 `5,000,000`, Item 28 `250,000`, Item 29 `4,750,000`, Item 30 `1,500,000`, Item 31 `3,250,000`, Item 32 `150,000`, Item 33 `3,400,000`, OSD `1,360,000`, Net Taxable Income `2,040,000`, Part II Items 14/16/21 `612,000`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). No editable splittable plain-text box >= 15.55 pt inner height on `1702rt-2018c`:
- President/Treasurer signature lines (`frm1702RT:txtSignaturePresident` `p1c82`, `frm1702RT:txtSignatureTreasurer` `p1c83`): `47.04 pt` outer cell with `10.05 pt` inner input height (< `15.55 pt`), single-line only.
- Signatory title/TIN cells (`frm1702RT:txtPg1Pt2Signatory1` `p1c89`, `txtPg1Pt2SignatoryTin1` `p1c91`, `txtPg1Pt2Signatory2` `p1c93`, `txtPg1Pt2SignatoryTin2` `p1c95`): `16.68 pt` outer cell with `14.76 pt` inner input height (< `15.55 pt`), single-line only.

## Side-by-side pairs (all 4 pages) & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`, `pair-100-p2-bottom.png`, `pair-100-p3-top.png`, `pair-100-p3-bottom.png`, `pair-100-p4-top.png`, `pair-100-p4-bottom.png`
- `crop-1-p1-header.png`, `crop-2-p1-part2.png`, `crop-3-p2-part4.png`, `crop-4-p3-sched1.png`, `crop-5-p4-sched3.png` — every digit, comb tick, separator, checkbox, and caption across all 4 pages matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1225`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/621c60c0bdd9c2761f86cb6fcaf5d89b851b0864/canvas-1702rt-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/621c60c0bdd9c2761f86cb6fcaf5d89b851b0864/canvas-1702rt-tour.mp4)
