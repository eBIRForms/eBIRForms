driver: gpui-agent-cli 0.5.0

# BIR Form 1707 Native Canvas Proof (PR #1200)

## Splittable-box check (`#1202`)

Merges `#1202` (`origin/feat/canvas-field-lines`). BIR Form 1707 has no editable splittable plain-text box ≥ 15.55pt:
- Tax Agent Accreditation No. (`frm1707:txtPg1Pt4TaxAcredNo`, `p1c118`, `115.1 × 19.3pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (filed blank), so it never holds a multi-line value.
- Date of Issue (`frm1707:txtPg1Pt4DateOfIssue`, `p1c120`, `86.0 × 19.3pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (filed blank), so it never holds a multi-line value.
- Date of Expiry (`frm1707:txtPg1Pt4DateOfExpiry`, `p1c122`, `87.6 × 19.3pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (filed blank), so it never holds a multi-line value.

## Summary

- Form: BIR Form 1707 (`1707-2021`, 2 printed pages)
- Suites: `canvas-1707-before-suite` (3/3 pass, with `canvas-1707-sheet-macos-web.json` variant), `canvas-1707-suite` (4/4 pass), `p718-suite` (2/2 pass), `p716-other-suite` (2/2 pass)
- Long non-zero centavo amounts filled: Schedule 2 Selling Price `2,345,678.90`, Schedule 3 Cost `1,111,111.01`, computing Item 10 `2,345,678.90`, Item 11 `1,111,111.01`, Item 12 `1,234,567.89`, Items 14/17/19 `185,185.18`.

## Side-by-side pairs (BEFORE HTML vs AFTER Canvas)

- Page 1 @ 100%:
  ![Page 1 100% pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/pair-100-p1.png)
- Page 2 @ 100%:
  ![Page 2 100% pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/pair-100-p2.png)
- Fit view:
  ![Fit pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/pair-fit.png)

## 400% equal-width boxed-digit crops

- Page 1 Items 1–4 (Date, Amended, ATC, Sheets):
  ![Page 1 Items 1-4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/crop-p1-date-sheets.png)
- Page 1 Item 5 (RDO Code `039`):
  ![Page 1 Item 5 RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/crop-p1-rdo.png)
- Page 1 Part II Amounts (Items 10–19):
  ![Page 1 Part II Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/crop-p1-part2-amounts.png)
- Page 2 Header (TIN & Taxpayer's Name):
  ![Page 2 TIN & Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/crop-p2-tin-name.png)
- Page 2 Schedule 2 (Shares, Stock Certificate Number, Selling Price, Total):
  ![Page 2 Schedule 2](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/crop-p2-sched2-amounts.png)
- Page 2 Schedule 3 (Particulars, Amount, Total):
  ![Page 2 Schedule 3](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/crop-p2-sched3-amounts.png)

## Form guide captures (Canvas cell click -> form field highlight)

- Page 2 Schedule 2 Stock (`AYALA LAND INC.`):
  ![Guide Page 2 Stock](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/guide-01-p2-stock.png)
- Page 1 Item 4 Sheets (`04`):
  ![Guide Page 1 Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/guide-02-p1-sheets.png)
- Page 1 Item 10 Taxable Base (`2,345,678.90`):
  ![Guide Page 1 Taxable Base](https://raw.githubusercontent.com/eBIRForms/eBIRForms/af4bc81c00f7bc7a61b9109ae60394cf22dfdd03/docs/proof/1200/guide-03-p1-taxbase.png)
