# BIR Form 1702EX — NSH Canvas Proof (PR #1221)

- **Form**: BIR Form 1702EX (`1702ex-2018`, 3 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1702ex-before-suite`: 3/3 pass (HTML baseline)
  - `canvas-1702ex-suite`: 4/4 pass (Canvas sheet + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Part IV Item 28 `5,000,000`, Item 29 `250,000`, Item 30 `4,750,000`, Item 31 `1,500,000`, Item 32 `3,250,000`, Item 33 `150,000`, Item 34 `3,400,000`, Item 38 OSD `1,360,000`, Item 39 `2,040,000`, Item 42/50 `125,000`, Item 51 `-125,000`; Part II Item 19 `125,000`, Item 20 `-125,000`, Item 21 `15,000`, Item 22 `15,000`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). No editable splittable plain-text box >= 15.55 pt on `1702ex-2018`:
- Signature lines (`p1c90`, `p1c91`, `44.76 pt` outer / `10.05 pt` inner): unmapped on `html-frozen/1702ex-2018/writer-cells.json`, filed blank, so they never hold a multi-line value.
- All editable fields on `1702ex-2018` are single-row boxed slots or checkboxes.

## Side-by-side pairs (all 3 pages) & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`, `pair-100-p2-bottom.png`, `pair-100-p3-top.png`, `pair-100-p3-bottom.png`
- `crop-1-p1-header.png`, `crop-2-p1-part1.png`, `crop-3-p1-part2.png`, `crop-4-p2-comp.png`, `crop-5-p2-osd.png`, `crop-6-p3-sched1.png` — every digit, comb tick, separator, checkbox, and caption across all 3 pages matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1221`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a6785b9e4531e08e548dcb133b03fa297c755bf8/canvas-1702ex-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a6785b9e4531e08e548dcb133b03fa297c755bf8/canvas-1702ex-tour.mp4)
