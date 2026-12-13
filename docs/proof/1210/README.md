driver: gpui-agent-cli 0.5.0

# BIR Form 2552 Canvas Print Preview Proof (PR #1210)

Linux before/after proof for BIR Form 2552 (Percentage Tax Return, January 2018 ENCS, 2 pages).

## Suites
- `canvas-2552-before-suite` (HTML baseline): 3/3 pass
- `canvas-2552-suite` (Canvas + Form guide): 4/4 pass
- `p718-suite`: 2/2 pass; `p716-other-suite`: 2/2 pass
- `cargo test --lib sheetdoc`: 15 passed, 1 ignored (`parses_2552_whole_with_filled_values`)

## Splittable plain-text boxes
BIR Form 2552 has no editable splittable plain-text box (>= 15.55pt height). Every `data-field-kind="text"` cell >= 15.55pt on `2552-2018` is unmapped:
- For Individual signature box (no writer key, `p1c109`, `257.2 x 38.40pt`): unmapped in `html-frozen/2552-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- For Non-Individual signature box (no writer key, `p1c110`, `314.5 x 38.40pt`): unmapped in `html-frozen/2552-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Tax Agent Accreditation No. (no writer key, `p1c114`, `114.4 x 19.92pt`): unmapped in `html-frozen/2552-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Issue (no writer key, `p1c116`, `100.0 x 19.92pt`): unmapped in `html-frozen/2552-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Expiry (no writer key, `p1c118`, `114.4 x 19.92pt`): unmapped in `html-frozen/2552-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.

## Full-page comparisons
![Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/318c0903767018f06cb0151403098beeee703ae0/docs/proof/1210/pair-fit.png)
![100% Page 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/318c0903767018f06cb0151403098beeee703ae0/docs/proof/1210/pair-100-p1.png)
![100% Page 2](https://raw.githubusercontent.com/eBIRForms/eBIRForms/318c0903767018f06cb0151403098beeee703ae0/docs/proof/1210/pair-100-p2.png)

## 400% boxed-digit and amount crops
![Items 1-3 Header](https://raw.githubusercontent.com/eBIRForms/eBIRForms/318c0903767018f06cb0151403098beeee703ae0/docs/proof/1210/crop-p1-header.png)
![Items 4-5 TIN and RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/318c0903767018f06cb0151403098beeee703ae0/docs/proof/1210/crop-p1-tin-rdo.png)
![Part II Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/318c0903767018f06cb0151403098beeee703ae0/docs/proof/1210/crop-p1-amounts.png)
![Part IV Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/318c0903767018f06cb0151403098beeee703ae0/docs/proof/1210/crop-p2-part4.png)

## Form guide
![Guide Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/318c0903767018f06cb0151403098beeee703ae0/docs/proof/1210/guide-sheets.png)
