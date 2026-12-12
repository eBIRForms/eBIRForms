# BIR Form 1601C — NSH Canvas Proof (PR #1220)

- **Form**: BIR Form 1601C (`1601c-2018`, 2 pages)
- **Base**: `feat/nsh-print-preview` (`91a317349`) + #1183, #1185, #1197, #1202
- **Suites (Linux)**:
  - `canvas-1601c-before-suite`: 3/3 pass (HTML baseline)
  - `canvas-1601c-suite`: 4/4 pass (Canvas sheet + 4 Form Guide clicks)
  - Regressions: `p718-suite` 2/2, `p716-suite` 5/5, `p716-other-suite` 2/2 pass
- **Filled values**: Part II Item 14 `1,500,000.00`, Item 15 `200,000.00`, Item 17 `100,000.00`, Item 21 `300,000.00`, Items 22/24 `1,200,000.00`, Items 25/27 `185,000.00`, Items 28/30 `35,000.00`, Item 31 `150,000.00`, Item 32 `37,500.00`, Item 33 `15,041.10`, Item 34 `20,000.00`, Item 35 `72,541.10`, Item 36 `222,541.10`.

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202). No editable splittable plain-text box >= 15.55 pt on `1601c-2018`:
- Tax Agent Accreditation No. (`txtTaxAgentNo`, `p1c154`, `21.18 pt`): `"kind": "hidden"` under `"1601C"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Issue (`txtDateIssue`, `p1c156`, `21.18 pt`): `"kind": "hidden"` under `"1601C"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Expiry (`txtDateExpiry`, `p1c158`, `21.18 pt`): `"kind": "hidden"` under `"1601C"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Signature lines (`p1c149`, `p1c150`, `24.12 pt` outer / `7.71 pt` inner): unmapped on `html-frozen/1601c-2018/writer-cells.json`, filed blank.

## Side-by-side pairs & 400% crops

- `pair-fit.png`, `pair-100-p1-top.png`, `pair-100-p1-bottom.png`, `pair-100-p2-top.png`
- `crop-1-p1-header.png`, `crop-2-p1-part1.png`, `crop-3-p1-comp.png`, `crop-4-p1-taxdue.png`, `crop-5-p2-sched1.png` — every digit, comb tick, decimal dot, separator, checkbox, and caption matches HTML tick-for-tick.

## Walkthrough media (`proof-media/1220`)

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/05b150613f14b3dbd87869a20ea47b874b96c8ed/canvas-1601c-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/05b150613f14b3dbd87869a20ea47b874b96c8ed/canvas-1601c-tour.mp4)
