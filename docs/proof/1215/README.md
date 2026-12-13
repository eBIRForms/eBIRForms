# BIR Form 1606 — NSH Canvas Proof (PR #1215)

- **Form**: BIR Form 1606 (`1606-2018`, 2 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1606-before-suite`: 3/3 pass (HTML baseline)
  - `canvas-1606-suite`: 4/4 pass (Canvas sheet + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Schedule 3 Item 1A Gross Selling Price `5,000,000.00` (Taxable Base `5,000,000.00`), Item 13 Tax Rate `6%`, Item 14 Tax Due `300,000.00`, Item 15 Less Tax Paid `50,000.00`, Item 16/18 Payable `250,000.00`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). BIR Form 1606 has no editable splittable plain-text box with height >= 15.55 pt:

- Tax Agent Accreditation No. (`p1c118`), Date of Issue (`p1c120`), Expiry Date (`p1c122`): unmapped on `html-frozen/1606-2018/writer-cells.json` (no writer key), filed blank, so they never hold a multi-line value.
- Signature lines (`p1c113`, `p1c114`): unmapped on `html-frozen/1606-2018/writer-cells.json` and `10.05 pt` inner height, filed blank.
- Schedule 1 row cells (`p2c29`, `p2c30`, `p2c31`) and `derived:sched1_total` (`p2c75`): `14.22 pt` inner height (under 15.55 pt).

## Side-by-side pairs & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`
- `crop-1-p1-header.png`, `crop-2-p1-part1.png`, `crop-3-p1-part2-top.png`, `crop-4-p1-part2-bot.png`, `crop-5-p2-sched3.png` — every digit, comb tick, separator, and decimal dot matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1215`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8ee8a7906f943342826ff47d9f1c9ef328f5c6b/canvas-1606-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8ee8a7906f943342826ff47d9f1c9ef328f5c6b/canvas-1606-tour.mp4)
