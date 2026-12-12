# BIR Form 1700 — Native NSH Canvas Print Preview Proof (PR #1211)

- **Branch**: `feat/canvas-1700` (base `feat/nsh-print-preview`)
- **Parser/Canvas merges**: #1183 (`feat/canvas-parser-insets-and-paths`), #1185 (`feat/canvas-parser-cell-chrome`), #1197 (`feat/canvas-parser-word-spacing`), #1202 (`feat/canvas-field-lines`)
- **Demo taxpayer**: Juana Santos, TIN `000-123-453-00000`, RDO `039`, `QUEZON CITY`, ZIP `1100`, Citizenship `FILIPINO`, Tax Year `2025`
- **Schedule 1 & Part V.A inputs**: Employer 1 `ALPHA MANUFACTURING CORP` (`1,250,000` gross / `120,000` withheld), Employer 2 `BETA LOGISTICS INC` (`450,000` gross / `45,000` withheld), Item 43A Non-Taxable/Exempt Compensation `90,000` — populating Part V.A (`1,700,000` / `90,000` / `1,610,000` / `305,000`), Part V.C (`165,000` / `140,000`), and Part III Items 26–36 (`305,000`, `165,000`, `140,000`, `35,000`, `11,092.60`, `20,000`, `66,093`, `206,093`).

## E2E Suites (Linux)

### BEFORE (`canvas-1700-before-suite`, HTML path)
| # | Recipe | Result | Duration |
|---|---|---|---:|
| 1 | `setup-1700` | pass | 172 ms |
| 2 | `fill-1700` | pass | 66474 ms |
| 3 | `sheet-1700` | pass | 5508 ms |

### AFTER (`canvas-1700-suite`, Native NSH Canvas)
| # | Recipe | Result | Duration |
|---|---|---|---:|
| 1 | `setup-1700` | pass | 181 ms |
| 2 | `fill-1700` | pass | 66530 ms |
| 3 | `sheet-1700` | pass | 5202 ms |
| 4 | `guide-1700` | pass | 20944 ms |

### Regression Suites
- `p718-suite`: 2/2 pass
- `p716-suite`: 5/5 pass
- `p716-other-suite`: 2/2 pass

## Visual Comparison (Sheet-only `compare -metric AE`)
| View | AE (5% fuzz) | AE (10% fuzz) | Pair |
|---|---:|---:|---|
| Fit | 205,052 | 174,618 | `pair-fit.png` |
| 100% Page 1 Top | 205,899 | 185,058 | `pair-100-p1-top.png` |
| 100% Page 1 Bottom | 175,423 | 151,169 | `pair-100-p1-bottom.png` |
| 100% Page 2 Top | 140,960 | 106,739 | `pair-100-p2-top.png` |

## 400% Boxed-Digit Crops
- `crop-p1-tin-rdo.png` — Page 1 TIN (`000-123-453-00000`) & RDO (`039`)
- `crop-p1-name-addr.png` — Page 1 Taxpayer Name & Registered Address
- `crop-p1-part3-amounts.png` — Page 1 Part III Items 26–35 (`305,000` through `206,093`)
- `crop-p1-item36-37.png` — Page 1 Item 36 Aggregate (`206,093`) & Item 37 Attachments (`02`)
- `crop-p2-part5a.png` — Page 2 Part V.A Items 42–47 (`1,700,000` / `90,000` / `1,610,000` / `305,000`)
- `crop-p2-sched1-totals.png` — Page 2 Schedule 1 employer amounts (`1,250,000` / `450,000` / `1,700,000`, withheld `120,000` / `45,000` / `165,000`)

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and verified `canvas-1700-suite` on Linux (4/4 pass). BIR Form 1700 has no editable splittable plain-text box ≥ 15.55 pt: all editable text and amount inputs on `1700-2018` use boxed character slots (`data-slot`), and the only non-slot text cell with outer height ≥ 15.55 pt is the signature line (`p1c116`, outer height `28.44 pt`, inner height `10.05 pt`), which is non-editable and filed blank.
