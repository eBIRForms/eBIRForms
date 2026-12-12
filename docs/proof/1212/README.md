driver: gpui-agent-cli 0.5.0

# BIR Form 2200-AN Canvas Print Preview Proof (PR #1212)

Linux before/after proof for BIR Form 2200-AN (Excise Tax Return for Automobiles and Non-Essential Goods, January 2018 ENCS, 2 pages).

## Suites
- `canvas-2200an-before-suite` (HTML baseline): 3/3 pass
- `canvas-2200an-suite` (Canvas + Form guide): 4/4 pass
- `p718-suite`: 2/2 pass; `p716-other-suite`: 2/2 pass
- `cargo test --lib sheetdoc`: 15 passed, 1 ignored (`parses_2200an_whole_with_filled_values`)

## Splittable plain-text boxes
BIR Form 2200-AN has no editable splittable plain-text box (>= 15.55pt height). Every `data-field-kind="text"` cell >= 15.55pt on `2200an-2018` is either unmapped, hidden, or numeric:
- For Individual signature box (no writer key, `p1c128`, `288.89 x 33.84pt`): unmapped in `html-frozen/2200an-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- For Non-Individual signature box (no writer key, `p1c129`, `287.95 x 33.84pt`): unmapped in `html-frozen/2200an-2018/writer-cells.json`, no entry in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Tax Agent Accreditation No. (`txtTaxAgentNo`, `p1c133`, `130.59 x 18.24pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (official control disabled at load, never written), filed blank, so it never holds a multi-line value.
- Date of Issue (`txtDateIssue`, `p1c135`, `86.4 x 18.24pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (official control disabled at load, never written), filed blank, so it never holds a multi-line value.
- Date of Expiry (`txtDateExpiry`, `p1c137`, `86.54 x 18.24pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (official control disabled at load, never written), filed blank, so it never holds a multi-line value.
- Part V Schedule 1A/1B/1C numeric columns (`p2c130`–`p2c264`, heights `16.56pt`–`20.88pt`): numeric unit counts (`"kind": "int"` in `forms/schema-overrides.json`), selling price/market value, and basic excise tax due amounts, not plain text.

## Full-page comparisons
![Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ed09979c17c74f934198eb1faa944226f20fde24/docs/proof/1212/pair-fit.png)
![100% Page 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ed09979c17c74f934198eb1faa944226f20fde24/docs/proof/1212/pair-100-p1.png)
![100% Page 2](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ed09979c17c74f934198eb1faa944226f20fde24/docs/proof/1212/pair-100-p2.png)

## 400% boxed-digit and amount crops
![Items 1-3 Header](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ed09979c17c74f934198eb1faa944226f20fde24/docs/proof/1212/crop-p1-header.png)
![Items 4-5 TIN and RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ed09979c17c74f934198eb1faa944226f20fde24/docs/proof/1212/crop-p1-tin-rdo.png)
![Part III Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ed09979c17c74f934198eb1faa944226f20fde24/docs/proof/1212/crop-p1-amounts.png)
![Page 2 Header](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ed09979c17c74f934198eb1faa944226f20fde24/docs/proof/1212/crop-p2-header.png)

## Form guide
![Guide Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ed09979c17c74f934198eb1faa944226f20fde24/docs/proof/1212/guide-sheets.png)
