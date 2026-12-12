# BIR Form 1702MX — NSH Canvas Proof (PR #1229)

- **Form**: BIR Form 1702MX (`1702mx-2018c`, 4 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1702mx-before-suite`: 3/3 pass (HTML baseline, all 4 pages)
  - `canvas-1702mx-suite`: 4/4 pass (Canvas sheet covering all 4 pages + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Schedule 2 Column C Regular Item 1 Sales `5,000,000`, Item 2 Returns `250,000`, Item 3 Net Sales `4,750,000`, Item 4 Cost `1,500,000`, Item 5 Gross Income `3,250,000`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). No editable splittable plain-text box >= 15.55 pt on `1702mx-2018c`:
- Signatory title/TIN cells (`frm1702MX:txtPg1Pt2TitleofSignatory` `p1c88`, `txtPg1Pt2TINofSignatory` `p1c90`, `txtPg1Pt2TitleofSignatory2` `p1c92`, `txtPg1Pt2TINofSignatory2` `p1c94`): `"kind": "hidden"` under `"1702MX"` in `forms/schema-overrides.json` (`14.70 pt` inner height), filed blank.
- Signature lines (`p1c81`, `p1c82`): unmapped in `writer-cells.json`, `10.05 pt` inner height, filed blank.
- Tall schedule columns (`p2c70`–`p3c215`, `17.28–19.08 pt` inner height): numeric money columns (`90.96 pt` wide) holding single-line formatted peso figures.

## Side-by-side pairs (all 4 pages) & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`, `pair-100-p2-bottom.png`, `pair-100-p3-top.png`, `pair-100-p3-bottom.png`, `pair-100-p4-top.png`, `pair-100-p4-bottom.png`
- `crop-1-p1-header.png`, `crop-2-p1-part2.png`, `crop-3-p2-sched2.png`, `crop-4-p3-sched4.png`, `crop-5-p4-sched7.png` — every digit, comb tick, separator, checkbox, and caption across all 4 pages matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1229`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/802f1f3a48a679df9f1fb963df96cee0cae40a8c/canvas-1702mx-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/802f1f3a48a679df9f1fb963df96cee0cae40a8c/canvas-1702mx-tour.mp4)
