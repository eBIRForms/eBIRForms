driver: gpui-agent-cli 0.5.0

# BIR Form 2200C Native Canvas Proof (PR #1201)

## Splittable-box check (`#1202`)

Merges `#1202` (`origin/feat/canvas-field-lines`). BIR Form 2200-C has no editable splittable plain-text box ≥ 15.55pt:
- Attorney's Roll No. / Tax Agent Accreditation No. (`frm2200C:txtPg1Pt4TaxAcredNo`, `p1c92`, `159.3 × 19.0pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (filed blank), so it never holds a multi-line value.
- Date of Issue (`frm2200C:txtPg1Pt4DateOfIssue`, `p1c94`, `86.9 × 19.0pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (filed blank), so it never holds a multi-line value.
- Date of Expiry (`frm2200C:txtPg1Pt4DateOfExpiry`, `p1c96`, `86.8 × 19.0pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (filed blank), so it never holds a multi-line value.

## Summary

- Form: BIR Form 2200C (`2200c-2018`, 2 printed pages)
- Suites: `canvas-2200c-before-suite` (3/3 pass, with `canvas-2200c-sheet-macos-web.json` variant), `canvas-2200c-suite` (4/4 pass), `p718-suite` (2/2 pass), `p716-other-suite` (2/2 pass)
- Long non-zero centavo amounts filled: Schedule 1 Net of VAT `1,111,111.01`, Schedule 1 Excisable Gross Receipts `2,345,678.90`, Item 19 Previous Payment `45,678.90`, computing Item 16 `117,284.00`, Item 20 `71,605.00`, Penalties `40,058.00`, Item 22 `111,663.00`, Schedule 1 VAT `428,889.09`, Total Amount Billed `4,002,963.00`.

## Side-by-side pairs (BEFORE HTML vs AFTER Canvas)

- Page 1 @ 100%:
  ![Page 1 100% pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/pair-100-p1.png)
- Page 2 @ 100%:
  ![Page 2 100% pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/pair-100-p2.png)
- Fit view:
  ![Fit pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/pair-fit.png)

## 400% equal-width boxed-digit crops

- Page 1 Items 1–4 (Date, Amended, ATC, Sheets):
  ![Page 1 Items 1-4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/crop-p1-date-atc-sheets.png)
- Page 1 Items 5–6 (TIN & RDO Code):
  ![Page 1 TIN & RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/crop-p1-tin-rdo.png)
- Page 1 Item 8A (ZIP Code):
  ![Page 1 ZIP](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/crop-p1-zip.png)
- Page 1 Part III Amounts (Items 16–24):
  ![Page 1 Part III Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/crop-p1-part3-amounts.png)
- Page 2 Header (TIN & Taxpayer's Name):
  ![Page 2 TIN & Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/crop-p2-tin-name.png)
- Page 2 Schedule 1 Row 1:
  ![Page 2 Schedule 1 Row 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/crop-p2-sched1-row1.png)

## Form guide captures (Canvas cell click -> form field highlight)

- Page 2 Schedule 1 Gross Receipts:
  ![Guide Page 2 Gross Receipts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/guide-01-p2-gr.png)
- Page 1 Item 1 Year:
  ![Guide Page 1 Year](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/guide-02-p1-year.png)
- Page 1 Item 5 TIN:
  ![Guide Page 1 TIN](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0a39771da68f15cd732eab8aeae8b4bcbe008ec2/docs/proof/1201/guide-03-p1-tin.png)
