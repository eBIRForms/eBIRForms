# BIR Form 0619E — NSH Canvas Proof (PR #1219)

- **Form**: BIR Form 0619E (`0619e-2018`, 1 page)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-0619e-before-suite`: 3/3 pass (HTML baseline)
  - `canvas-0619e-suite`: 4/4 pass (Canvas sheet + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Part II Item 14 `123,456.78`, Item 15 `23,456.78`, Item 16 `100,000.00`, Item 17A `25,000.00`, Item 17B `10,027.40`, Item 17C `15,000.00`, Item 17D `50,027.40`, Item 18 `150,027.40`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). No editable splittable plain-text box >= 15.55 pt on `0619e-2018`:
- Tax Agent Accreditation No. (`txtTaxAgentNo`, `p1c92`, `23.34 pt`): `"kind": "hidden"` under `"0619E"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Issue (`txtDateIssue`, `p1c94`, `23.34 pt`): `"kind": "hidden"` under `"0619E"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Expiry (`txtDateExpiry`, `p1c96`, `23.34 pt`): `"kind": "hidden"` under `"0619E"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Signature lines (`p1c87`, `p1c88`, `43.32 pt` outer / `10.05 pt` inner): unmapped on `html-frozen/0619e-2018/writer-cells.json`, filed blank.

## Side-by-side pairs & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`
- `crop-1-header.png`, `crop-2-part1.png`, `crop-3-address.png`, `crop-4-remit.png`, `crop-5-total.png` — every digit, comb tick, decimal dot, separator, checkbox, and caption matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1219`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/8663e8ac6392357a4b502070a2b9228ca7edce7f/canvas-0619e-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/8663e8ac6392357a4b502070a2b9228ca7edce7f/canvas-0619e-tour.mp4)
