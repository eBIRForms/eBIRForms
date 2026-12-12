driver: gpui-agent-cli 0.5.0

# BIR Form 2550M Canvas Print Preview Proof (PR #1213)

Linux before/after proof for BIR Form 2550M (Monthly Value-Added Tax Declaration, February 2007 ENCS, 2 pages).

## Suites
- `canvas-2550m-before-suite` (HTML baseline): 3/3 pass
- `canvas-2550m-suite` (Canvas + Form guide): 4/4 pass
- `p718-suite`: 2/2 pass; `p716-other-suite`: 2/2 pass
- `cargo test --lib sheetdoc`: 18 passed, 1 ignored (`parses_2550m_whole_with_filled_values`)

## Splittable plain-text boxes
BIR Form 2550M has no editable splittable plain-text box (>= 15.55pt height). Every `data-field-kind="text"` cell >= 15.55pt on `2550m-2007` is either unmapped or a computed numeric schedule total:
- Signature/verification block boxes (no writer keys, `p1c189` `553.92 x 32.4pt`, `p1c190` `553.92 x 39.6pt`, `p1c191` `553.92 x 23.76pt`): unmapped in `html-frozen/2550m-2007/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so they never hold a multi-line value.
- Schedule 4/5 Input Tax numeric totals (`txtTotalInputTaxnotDirectSched4` `p2c76` `109.56 x 25.92pt`, `txtTotalInputSaletoGovernmentSched4` `p2c77` `109.56 x 17.28pt`, `txtProductnotDirectSched5` `p2c81` `109.56 x 25.92pt`, `txtTotal20CSched5` `p2c226` `109.56 x 21.36pt`): computed numeric VAT amounts, not plain text.

## Full-page comparisons

The HTML (before) captures were retaken on the reference commit `bbda88e97` (the shared base, no form canvas markers except 2551Q) with this branch's recipes; run linux-20261212-210658.
![Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/086ee7a5e7fae4073b6802f972084c38d703d70a/docs/proof/1213/pair-fit.png)
![100% Page 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/086ee7a5e7fae4073b6802f972084c38d703d70a/docs/proof/1213/pair-100-p1.png)
![100% Page 2](https://raw.githubusercontent.com/eBIRForms/eBIRForms/086ee7a5e7fae4073b6802f972084c38d703d70a/docs/proof/1213/pair-100-p2.png)

## 400% boxed-digit and amount crops
![Items 1-3 Header](https://raw.githubusercontent.com/eBIRForms/eBIRForms/086ee7a5e7fae4073b6802f972084c38d703d70a/docs/proof/1213/crop-p1-header.png)
![Items 4-5 TIN and RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/086ee7a5e7fae4073b6802f972084c38d703d70a/docs/proof/1213/crop-p1-tin-rdo.png)
![Part II Sales & Output Tax](https://raw.githubusercontent.com/eBIRForms/eBIRForms/086ee7a5e7fae4073b6802f972084c38d703d70a/docs/proof/1213/crop-p1-sales-vat.png)
![Page 2 Schedule 4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/086ee7a5e7fae4073b6802f972084c38d703d70a/docs/proof/1213/crop-p2-sched4.png)

## Form guide
![Guide Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/086ee7a5e7fae4073b6802f972084c38d703d70a/docs/proof/1213/guide-sheets.png)
