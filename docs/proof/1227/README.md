# BIR Form 1701 — NSH Canvas Proof (PR #1227)

- **Form**: BIR Form 1701 (`1701-2018`, 4 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1701-before-suite`: 3/3 pass (HTML baseline, all 4 pages)
  - `canvas-1701-suite`: 4/4 pass (Canvas sheet covering all 4 pages + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Schedule 3.A Item 8 Sales `2,500,000`, Item 11 Cost `1,000,000`, Schedule 4 Item 17d `WAREHOUSE MAINTENANCE SERVICES` / `150,000`, Part VI & Part II Tax Payable `240,000`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). No editable box on `1701-2018` splits onto two lines under `fit_plain_text`:
- Schedule 3.B Item 27 specify (`frm1701:txtPg3IShed3_27Desc`, `p3c16`) and Schedule 4 Item 17d specify (`frm1701:txtPg3IShed4_17dDesc`, `p3c98`): `17.16 pt` outer / `16.20 pt` inner height with `.fh48` (`9 pt`) and A4-scaled Legal floor `8.36 pt`; two lines require `8.36 pt * 2.08 = 17.39 pt > 16.20 pt`, so longer values overflow to the flow sheet rather than splitting onto two lines.
- Signature line (`p1c125`): unmapped in `writer-cells.json`, `10.05 pt` inner height, filed blank.

## Side-by-side pairs (all 4 pages) & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`, `pair-100-p2-bottom.png`, `pair-100-p3-top.png`, `pair-100-p3-bottom.png`, `pair-100-p4-top.png`, `pair-100-p4-bottom.png`
- `crop-1-p1-header.png`, `crop-2-p1-part2.png`, `crop-3-p2-sched3.png`, `crop-4-p3-sched4.png`, `crop-5-p4-part6.png` — every digit, comb tick, separator, checkbox, and caption across all 4 pages matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1227`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/efc8e7899c130cca9364858078567595a0e51f25/canvas-1701-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/efc8e7899c130cca9364858078567595a0e51f25/canvas-1701-tour.mp4)
