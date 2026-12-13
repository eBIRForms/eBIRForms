driver: gpui-agent-cli 0.5.0

# BIR Form 1801 Canvas Print Preview Proof (PR #1209)

Linux before/after proof for BIR Form 1801 (Estate Tax Return, January 2018 ENCS, 2 pages).

## Suites
- `canvas-1801-before-suite` (HTML baseline): 3/3 pass
- `canvas-1801-suite` (Canvas + Form guide): 4/4 pass
- `p718-suite`: 2/2 pass; `p716-other-suite`: 2/2 pass
- `cargo test --lib sheetdoc`: 15 passed, 1 ignored (`parses_1801_whole_with_filled_values`)

## Splittable plain-text boxes
BIR Form 1801 has no editable splittable plain-text box (>= 15.55pt height). Every `data-field-kind="text"` cell >= 15.55pt on `1801-2018` is either a Part IV numeric amount column (`p2c13`-`p2c56`, never wrapped) or unmapped:
- Signature box (no writer key, `p1c116`, `567.6 x 34.92pt`): unmapped in `html-frozen/1801-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Tax Agent Accreditation No. (no writer key, `p1c119`, `131.3 x 18.42pt`): unmapped in `html-frozen/1801-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Issue (no writer key, `p1c121`, `102.1 x 18.42pt`): unmapped in `html-frozen/1801-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Expiry (no writer key, `p1c123`, `106.6 x 18.42pt`): unmapped in `html-frozen/1801-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.

## Full-page comparisons
![Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7e89287ce3afad9c2c420a7f83293c43e9353e3/docs/proof/1209/pair-fit.png)
![100% Page 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7e89287ce3afad9c2c420a7f83293c43e9353e3/docs/proof/1209/pair-100-p1.png)
![100% Page 2](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7e89287ce3afad9c2c420a7f83293c43e9353e3/docs/proof/1209/pair-100-p2.png)

## 400% boxed-digit and amount crops
![Items 1-4 Header](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7e89287ce3afad9c2c420a7f83293c43e9353e3/docs/proof/1209/crop-p1-header.png)
![Items 5-6 TIN and RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7e89287ce3afad9c2c420a7f83293c43e9353e3/docs/proof/1209/crop-p1-tin-rdo.png)
![Part II Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7e89287ce3afad9c2c420a7f83293c43e9353e3/docs/proof/1209/crop-p1-amounts.png)
![Part IV Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7e89287ce3afad9c2c420a7f83293c43e9353e3/docs/proof/1209/crop-p2-amounts.png)

## Form guide
![Guide Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7e89287ce3afad9c2c420a7f83293c43e9353e3/docs/proof/1209/guide-sheets.png)
