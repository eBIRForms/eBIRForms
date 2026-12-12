driver: gpui-agent-cli 0.5.0

# BIR Form 1702Q — Native Canvas Print Preview Proof (PR #1198)

- **Branch**: `feat/canvas-1702q`
- **Before binary**: `3c7ea224` (`canvas-1702q-before-suite`, HTML preview)
- **After binary**: `d62ae24f` (`canvas-1702q-suite`, native NSH Canvas preview)
- **Parser PRs merged**: #1183 (`feat/canvas-parser-insets-and-paths`), #1185 (`feat/canvas-parser-cell-chrome`), #1197 (`feat/canvas-parser-word-spacing`)

## Suite Runs

### BEFORE (`canvas-1702q-before-suite`)
| # | Recipe | Result | Duration |
|---|---|---|---:|
| 1 | `setup-1702q` | pass | 166 ms |
| 2 | `fill-1702q` | pass | 16419 ms |
| 3 | `sheet-1702q` | pass | 4724 ms |

### AFTER (`canvas-1702q-suite`)
| # | Recipe | Result | Duration |
|---|---|---|---:|
| 1 | `setup-1702q` | pass | 162 ms |
| 2 | `fill-1702q` | pass | 16170 ms |
| 3 | `sheet-1702q` | pass | 4352 ms |
| 4 | `guide-1702q` | pass | 20948 ms |

### Regression Suites (After Binary)
| Suite | Result | Recipes |
|---|---|---|
| `p718-suite` | pass | 2/2 |
| `p716-suite` | pass | 5/5 |
| `p716-other-suite` | pass | 2/2 |

## Side-by-Side Pairs (HTML left, Canvas right)

| View | Sheet-only `compare -metric AE` (5% / 10% fuzz) | Pair |
|---|---:|---|
| Fit width | 201,985 / 174,989 | [pair-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/pair-fit.png) |
| 100% Page 1 top | 191,934 / 169,602 | [pair-100-p1-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/pair-100-p1-top.png) |
| 100% Page 1 bottom | 152,271 / 127,126 | [pair-100-p1-bottom.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/pair-100-p1-bottom.png) |
| 100% Page 2 top | 148,610 / 114,058 | [pair-100-p2-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/pair-100-p2-top.png) |

## 400% Boxed-Digit Crops (HTML above, Canvas below)

- [TIN & RDO (Items 6–7)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/crop-tin-rdo.png)
- [Header, Year Ended & ATC (Items 1–5)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/crop-header-dates-atc.png)
- [ZIP Code (Item 9A)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/crop-zip.png)
- [Part II Amounts (Items 14–25: 941,358 / 123,456 / 817,902 / 204,476 / 51,898 / 30,000 / 286,374 / 1,104,276)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/crop-amounts-p1.png)
- [Number of Attachments (Item 26)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/crop-attachments.png)
- [Page 2 TIN & Registered Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/crop-p2-tin-name.png)

## 600% Page 2 Items 9–11 Crops (HTML above, Canvas below)

- [Page 2 Schedule 1 Items 9–11 (Exempt `0,000` with `word-spacing: 6.8343pt` via #1197)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/crop-p2-sched1-items9-11-600.png)
- [Page 2 Schedule 2 Items 9–11 (non-zero `3,765,433` / `25%` / `941,358`)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/crop-p2-sched2-items9-11-600.png)

## Form Guide Captures

- [Amended Return (Item 4)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/guide-amended.png)
- [RDO Code (Item 7)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/guide-sheets.png)
- [Contact Number (Item 10)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/guide-name.png)
- [Number of Attachments (Item 26)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/guide-remitted.png)

## Walkthrough Media

- [1702q-walkthrough.gif](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0fcc9abdd409f8edda31ce0f76d659cbb6800ccb/1702q-walkthrough.gif)
- [1702q-walkthrough.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/0fcc9abdd409f8edda31ce0f76d659cbb6800ccb/1702q-walkthrough.mp4)

## Receipts

- [receipt-before-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/receipt-before-sheet.json)
- [receipt-after-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/receipt-after-sheet.json)
- [receipt-after-guide.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/04ae854b42cb0c06c3bc2a90337c9fb4c2e0b141/docs/proof/1198/receipt-after-guide.json)

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and re-ran `canvas-1702q-suite` on Linux (4/4 pass). BIR Form 1702Q has no editable splittable plain-text box ≥ 15.55 pt.
