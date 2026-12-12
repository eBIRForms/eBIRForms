# BIR Form 1602Q — NSH Canvas Proof (PR #1224)

- **Form**: BIR Form 1602Q (`1602q-2019`, 3 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1602q-before-suite`: 3/3 pass (HTML baseline, all 3 pages)
  - `canvas-1602q-suite`: 4/4 pass (Canvas sheet covering all 3 pages + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Schedule 1 Item 1 `2,500,000.00` (20% tax withheld `500,000.00` -> Part II Items 14 & 17), Part II Items 18–20 `125,000.00` / `100,000.00` / `50,000.00` (Total Remittances Item 22 `275,000.00`, Tax Still Due Item 23 `225,000.00`, Surcharge `56,250.00`, Interest `16,717.81`, Compromise `20,000.00`).

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). No editable splittable plain-text box >= 15.55 pt on `1602q-2019`:
- Tax Agent Accreditation No. / Date of Issue / Date of Expiry (`p1c123`, `p1c125`, `p1c127`, `22.32 pt`): unmapped on `html-frozen/1602q-2019/writer-cells.json`, filed blank, so they never hold a multi-line value.
- Signature line (`p1c205`, `35.04 pt` outer / `7.71 pt` inner): unmapped on `html-frozen/1602q-2019/writer-cells.json`, filed blank, so it never holds a multi-line value.
- Schedule 2 & 3 Tax Rate cells (`p2c166`, `p2c176`, `p2c186`, `p2c206`, `p2c216`, `p2c226`): `15.36 pt` inner height (< `15.55 pt`) and narrow numeric percentage inputs.

## Side-by-side pairs (all 3 pages) & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`, `pair-100-p2-bottom.png`, `pair-100-p3-top.png`, `pair-100-p3-bottom.png`
- `crop-1-p1-header.png`, `crop-2-p1-part1.png`, `crop-3-p1-part2.png`, `crop-4-p2-sched1.png`, `crop-5-p3-top.png` — every digit, comb tick, separator, checkbox, and caption matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1224`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9f44379a69eb96b89c9af4bc865e564d96e526c0/canvas-1602q-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9f44379a69eb96b89c9af4bc865e564d96e526c0/canvas-1602q-tour.mp4)
