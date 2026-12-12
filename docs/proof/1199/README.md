driver: gpui-agent-cli 0.5.0

# BIR Form 1604E — Native Canvas Print Preview Proof (PR #1199)

- **Branch**: `feat/canvas-1604e`
- **Before binary**: `2f2e92e6` (`canvas-1604e-before-suite`, HTML preview)
- **After binary**: `0c465534` (`canvas-1604e-suite`, native NSH Canvas preview)
- **Parser PRs merged**: #1183 (`feat/canvas-parser-insets-and-paths`), #1185 (`feat/canvas-parser-cell-chrome`)

## Suite Runs

### BEFORE (`canvas-1604e-before-suite`)
| # | Recipe | Result | Duration |
|---|---|---|---:|
| 1 | `setup-1604e` | pass | 162 ms |
| 2 | `fill-1604e` | pass | 17313 ms |
| 3 | `sheet-1604e` | pass | 4260 ms |

### AFTER (`canvas-1604e-suite`)
| # | Recipe | Result | Duration |
|---|---|---|---:|
| 1 | `setup-1604e` | pass | 218 ms |
| 2 | `fill-1604e` | pass | 17100 ms |
| 3 | `sheet-1604e` | pass | 4163 ms |
| 4 | `guide-1604e` | pass | 20943 ms |

### Regression Suites (After Binary)
| Suite | Result | Recipes |
|---|---|---|
| `p718-suite` | pass | 2/2 |
| `p716-suite` | pass | 5/5 |
| `p716-other-suite` | pass | 2/2 |

## Side-by-Side Pairs (HTML left, Canvas right)

| View | Sheet-only `compare -metric AE` (5% / 10% fuzz) | Pair |
|---|---:|---|
| Fit width | 193,824 / 166,197 | [pair-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/pair-fit.png) |
| 100% Page 1 top | 184,326 / 161,882 | [pair-100-p1-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/pair-100-p1-top.png) |
| 100% Page 1 bottom | 138,311 / 114,252 | [pair-100-p1-bottom.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/pair-100-p1-bottom.png) |
| 100% Page 2 top | 50,788 / 38,324 | [pair-100-p2-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/pair-100-p2-top.png) |

## 400% Boxed-Digit Crops (HTML above, Canvas below)

- [Header Year, Amended & Sheets (Items 1–3)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/crop-header-year-sheets.png)
- [TIN & RDO (Items 4–5)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/crop-tin-rdo.png)
- [ZIP Code (Item 7A)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/crop-zip.png)
- [Part II Schedule 1 Amounts (Q1, Q2 & TOTAL)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/crop-sched1-amounts.png)
- [Page 2 TIN & Withholding Agent's Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/crop-p2-tin-name.png)

## Form Guide Captures

- [Amended Return (Item 2)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/guide-amended.png)
- [Number of Sheet/s Attached (Item 3)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/guide-sheets.png)
- [RDO Code (Item 5)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/guide-name.png)
- [Withholding Agent's Name (Item 6)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/guide-remitted.png)

## Walkthrough Media

- [1604e-walkthrough.gif](https://raw.githubusercontent.com/eBIRForms/eBIRForms/e67df189a1bcad70d3f1adcd82c43ec6df3a97df/1604e-walkthrough.gif)
- [1604e-walkthrough.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/e67df189a1bcad70d3f1adcd82c43ec6df3a97df/1604e-walkthrough.mp4)

## Receipts

- [receipt-before-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/receipt-before-sheet.json)
- [receipt-after-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/receipt-after-sheet.json)
- [receipt-after-guide.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4e1cb1ba84e815764092f4a656c88a69ea10ce04/docs/proof/1199/receipt-after-guide.json)

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and re-ran `canvas-1604e-suite` on Linux (4/4 pass). BIR Form 1604-E has no editable splittable plain-text box ≥ 15.55 pt.
