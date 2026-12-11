driver: gpui-agent-cli 0.5.0

# BIR Form 1702Q — Native Canvas Print Preview Proof (PR #1198)

- **Branch**: `feat/canvas-1702q`
- **Before binary**: `2f2e92e6` (`canvas-1702q-before-suite`, HTML preview)
- **After binary**: `304d6c0e` (`canvas-1702q-suite`, native NSH Canvas preview)
- **Parser PRs merged**: #1183 (`feat/canvas-parser-insets-and-paths`), #1185 (`feat/canvas-parser-cell-chrome`)

## Suite Runs

### BEFORE (`canvas-1702q-before-suite`)
| # | Recipe | Result | Duration |
|---|---|---|---:|
| 1 | `setup-1702q` | pass | 198 ms |
| 2 | `fill-1702q` | pass | 5071 ms |
| 3 | `sheet-1702q` | pass | 5114 ms |

### AFTER (`canvas-1702q-suite`)
| # | Recipe | Result | Duration |
|---|---|---|---:|
| 1 | `setup-1702q` | pass | 176 ms |
| 2 | `fill-1702q` | pass | 4881 ms |
| 3 | `sheet-1702q` | pass | 4803 ms |
| 4 | `guide-1702q` | pass | 21072 ms |

### Regression Suites (After Binary)
| Suite | Result | Recipes |
|---|---|---|
| `p718-suite` | pass | 2/2 |
| `p716-suite` | pass | 5/5 |
| `p716-other-suite` | pass | 2/2 |

## Side-by-Side Pairs (HTML left, Canvas right)

| View | Sheet-only `compare -metric AE` (5% / 10% fuzz) | Pair |
|---|---:|---|
| Fit width | 197,937 / 171,431 | [pair-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/pair-fit.png) |
| 100% Page 1 top | 188,544 / 166,523 | [pair-100-p1-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/pair-100-p1-top.png) |
| 100% Page 1 bottom | 150,839 / 125,849 | [pair-100-p1-bottom.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/pair-100-p1-bottom.png) |
| 100% Page 2 top | 146,005 / 111,756 | [pair-100-p2-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/pair-100-p2-top.png) |

## 400% Boxed-Digit Crops (HTML above, Canvas below)

- [TIN & RDO (Items 6–7)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/crop-tin-rdo.png)
- [Header, Year Ended & ATC (Items 1–5)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/crop-header-dates-atc.png)
- [ZIP Code (Item 9A)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/crop-zip.png)
- [Part II Amounts (Items 14–25)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/crop-amounts-p1.png)
- [Number of Attachments (Item 26)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/crop-attachments.png)
- [Page 2 TIN & Registered Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/crop-p2-tin-name.png)
- [Page 2 Schedule 1 Rates & Item 11](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/crop-p2-sched1-rates.png)

## Form Guide Captures

- [Amended Return (Item 4)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/guide-amended.png)
- [RDO Code (Item 7)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/guide-sheets.png)
- [Contact Number (Item 10)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/guide-name.png)
- [Number of Attachments (Item 26)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/guide-remitted.png)

## Walkthrough Media

- [1702q-walkthrough.gif](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6759c7337f8a2cee9c215f3901e770fbd4cebb92/1702q-walkthrough.gif)
- [1702q-walkthrough.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6759c7337f8a2cee9c215f3901e770fbd4cebb92/1702q-walkthrough.mp4)

## Receipts

- [receipt-before-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/receipt-before-sheet.json)
- [receipt-after-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/receipt-after-sheet.json)
- [receipt-after-guide.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a714aa1d3b77a050717e53f4e7f94babc0be1ca8/docs/proof/1198/receipt-after-guide.json)
