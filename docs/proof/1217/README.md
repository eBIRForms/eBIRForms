# BIR Form 1701A — NSH Canvas Proof (PR #1217)

- **Form**: BIR Form 1701A (`1701a-2018`, 2 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1701a-before-suite`: 3/3 pass (HTML baseline)
  - `canvas-1701a-suite`: 4/4 pass (Canvas sheet + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Part IV.A Item 36 `2,500,000`, Item 37 `100,000`, Item 38 `2,400,000`, Item 39 OSD `960,000`, Item 40 `1,440,000`, Item 41 `125,000`, Item 45 `1,565,000`, Item 46 Tax Due `293,750`, Part IV.C Item 58/64 `50,000`, Item 65 & Part II Item 22/24/29/30 `243,750`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202).
- Editable plain-text boxes >= 15.55 pt: `frm1701A:txt41Desc` (`p2c29`, `311.59 pt x 18.24 pt`), `frm1701A:txt42Desc` (`p2c34`, `18.27 pt`), `frm1701A:txt50Desc` (`p2c62`, `18.24 pt`), and `frm1701A:txt51Desc` (`p2c67`, `18.26 pt`) are capped at `m: 50` characters in `forms/forms-schema.json`. Item 41 was filled with the 50-character wide-letter value `COMMERCIAL WAREHOUSE MANAGEMENT MACHINERY SHOWROOM`; it fits on a single line at the box's type size on both HTML and Canvas (`crop-5-p2-item41.png`).
- Signature line (`p1c112`, `37.68 pt` cell height, `10.05 pt` inner height): unmapped on `html-frozen/1701a-2018/writer-cells.json`, filed blank.

## Side-by-side pairs & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`
- `crop-1-p1-header.png`, `crop-2-p1-part2.png`, `crop-3-p2-part4a.png`, `crop-4-p2-part4c.png`, `crop-5-p2-item41.png` — every digit, comb tick, separator, checkbox, and caption matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1217`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d62a9970b55c109ce1882a12e015e0b9f0341310/canvas-1701a-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d62a9970b55c109ce1882a12e015e0b9f0341310/canvas-1701a-tour.mp4)
