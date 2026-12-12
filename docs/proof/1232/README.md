# BIR Form 2550Q — NSH Canvas Proof (PR #1232)

- **Form**: BIR Form 2550Q (`2550q-2024`, 2 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-2550q-before-suite`: 3/3 pass (HTML baseline, both pages)
  - `canvas-2550q-suite`: 4/4 pass (Canvas sheet covering both pages + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Part IV Item 31 Vatable Sales `2,500,000.00` (12% Output VAT `300,000.00`), Item 44 Domestic Purchases `1,000,000.00` (12% Input VAT `120,000.00`), computing Item 21 / Item 26 Net VAT Payable `180,000.00`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). No editable splittable plain-text box >= 15.55 pt on `2550q-2024`:
- Tax Agent Accreditation No. / Date of Issue / Expiry Date (`p1c115`, `p1c117`, `p1c119`, `18.76 pt` inner height): unmapped in `writer-cells.json`, filed blank, so they never hold a multi-line value.
- Signature lines (`p1c110`, `p1c111`, `10.05 pt` inner height): unmapped in `writer-cells.json`, filed blank.
- Schedule 2 Add: Ratable portion of Input Tax (`frm2550qv2024:sched2TotalRatable`, `p2c210`, `26.50 pt` inner height): `"kind": "money"` under `"2550Q"` in `forms/schema-overrides.json` (computed numeric peso/centavo field, not a plain-text box).
- Taxpayer Name (`p1c39`), Address (`p1c42`), and Special Law/Treaty (`p1c56`) are comb-slot boxed fields (`data-slot`), and Item 19 Specify (`frm2550qv2024:addSpecifyNo19`, `p1c205`) has `10.05 pt` inner height.

## Side-by-side pairs (both pages) & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`, `pair-100-p2-bottom.png`
- `crop-1-p1-header.png`, `crop-2-p1-part2.png`, `crop-3-p1-part3.png`, `crop-4-p2-sales.png`, `crop-5-p2-purchases.png` — every digit, comb tick, separator, checkbox, and caption across both pages matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1232`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/bc5e91e2c49ddd03e835edf7a88baafff394df7e/canvas-2550q-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/bc5e91e2c49ddd03e835edf7a88baafff394df7e/canvas-2550q-tour.mp4)
