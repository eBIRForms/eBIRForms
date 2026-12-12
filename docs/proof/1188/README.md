driver: gpui-agent-cli 0.5.0

# BIR Form 2000 — Native NSH Canvas Print Preview Proof (PR #1188)

- Form: BIR Form No. 2000 (Monthly Documentary Stamp Tax Declaration/Return, January 2018 ENCS, frozen slug `2000-dst-2018`, 2 pages)
- Branch: `feat/canvas-2000` (base `feat/nsh-print-preview` @ `2f2e92e6521bd78163478048d2d03804d5253be9`)
- Functional commit: `8f8509ad4` (merged with base at `bc3a1b2e3`)
- Proof captures commit: `e9107de311c033b192439c5227476c6225b675a4`
- Proof media commit (`proof-media/1188`): `b4c2de1045c9d71e07d7c84bca06cff175bcd4a1`

## Splittable-box check (`#1202`)

Merges `#1202` (`origin/feat/canvas-field-lines`). BIR Form 2000 has **no** editable splittable plain-text box ≥ 15.55pt: `p1c78` (`txtTaxAgentNo`, `126.5 × 23.6pt`), `p1c80` (`txtDateIssue`), and `p1c82` (`txtDateExpiry`) are `kind: "hidden"` in `forms/schema-overrides.json`, and `p2c15`/`p2c23`/`p2c31` are Schedule 1 Tax Rate numeric/percent fields. Existing `canvas-2000-fill.json`, `canvas-2000-fill-macos.json`, and `canvas-2000-fill-windows.json` stay untouched and in sync.

## Before (HTML) vs. After (NSH Canvas)

### Fit width

![Before vs After Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/pair-fit.png)

- Full window RMSE: `9185.92 (0.140168)` (difference dominated by the Form guide toolbar switch added on Canvas)
- Sheet-only crop RMSE (`940x1040+0+60`): `9431.69 (0.143918)`

### 100% zoom (Page 1 & Page 2)

![Before vs After 100% Page 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/pair-100.png)

- Full window RMSE: `7636.82 (0.11653)`

![Before vs After 100% Page 2](pair-100-p2.png)

### Cell-by-cell inspection

- Header: BIR seal, title block, and `2000 01/18ENCS P1` barcode match the HTML baseline.
- Items 1–3: Month/Year `01 / 2026`, Amended Return `X` (Yes), Number of Sheet/s Attached `04` sit in their comb cells.
- Part I (Items 4–13): TIN `000 - 123 - 453 - 00000`, RDO `039`, Name `JUANA SANTOS`, Address `QUEZON CITY`, ZIP `1100`, Other Party `X` Creditor/Mortgagor/etc., and Mode of Affixture `X` eDST System render in exact alignment with the printed boxes.
- Part II & Part III: Computation of Payable rows (Items 14–19), decimal separators, signature block, and Details of Payment (Items 20–23) match the HTML baseline.

## Form guide proof

![Form guide walkthrough](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b4c2de1045c9d71e07d7c84bca06cff175bcd4a1/guide-2000.gif)

Video: [guide-2000.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b4c2de1045c9d71e07d7c84bca06cff175bcd4a1/guide-2000.mp4)

| Step | Clicked sheet cell | Highlighted form target | Capture |
|---|---|---|---|
| 1 | Item 3 — Number of Sheet/s Attached (`p1c8`) | `fp-highlight-0:2` | [guide-01-sheets.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/guide-01-sheets.png) |
| 2 | Item 2 — Amended Return Yes (`p1c9`) | `fp-highlight-0:1` | [guide-02-amended.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/guide-02-amended.png) |
| 3 | Item 10 — Other Party Creditor/Mortgagor/etc. (`p1c35`) | `fp-highlight-1:7` | [guide-03-party.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/guide-03-party.png) |
| 4 | Item 13 — Mode of Affixture eDST System (`p1c42`) | `fp-highlight-1:10` | [guide-04-mode.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/guide-04-mode.png) |

## Verification

- Rust unit tests (`sheetdoc::tests`, `print::tests`): 13 passed, 0 failed, 1 ignored (`parses_2000_fields_and_writer_keys`, `only_a_form_the_canvases_draw_is_parsed_for_them`)
- `nsh check` and `nsh build`: passed
- Linux e2e suites (`gpui-agent-cli 0.5.0`):
  - `canvas-2000-before-suite`: 3/3 pass ([receipt-before.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/receipt-before.json))
  - `canvas-2000-suite`: 4/4 pass ([receipt-after-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/receipt-after-sheet.json), [receipt-after-guide.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/receipt-after-guide.json))
  - `p718-suite`: 2/2 pass
  - `p716-other-suite`: 2/2 pass

## 400% boxed digit row crops

Every boxed digit row in `before-100.png` vs `after-100.png` was cropped at equal width and inspected at 400% (all digits, ticks, spacers, and decimal dots match):

- Items 1–3 (Date, Amended, Sheets): ![Items 1-3 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/crop-item1-3-date-sheets.png)
- Item 4 TIN & Item 5 RDO Code: ![Item 4 TIN & Item 5 RDO 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/crop-item4-5-tin-rdo.png)
- Item 7A ZIP Code: ![Item 7A ZIP 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/crop-item7a-zip.png)
- Part II Amounts (Items 14–16): ![Part II Amounts 14-16 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/crop-part2-amounts-14-16.png)
- Part II Amounts (Items 17A–19): ![Part II Amounts 17A-19 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0453a254f4df6d85775547a7b4b8677a36730fa5/docs/proof/1188/crop-part2-amounts-17-19.png)
