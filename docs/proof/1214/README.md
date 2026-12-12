# BIR Form 1601FQ — Native NSH Canvas Print Preview Proof (PR #1214)

- **Branch**: `feat/canvas-1601fq` (base `feat/nsh-print-preview`)
- **Parser/Canvas merges**: #1183, #1185, #1197, #1202 (`origin/feat/canvas-field-lines`)
- **Demo taxpayer**: Juana Santos, TIN `000-123-453-00000`, RDO `039`, `QUEZON CITY`, ZIP `1100`, Year `2026`, Q1
- **Part II amounts**: Items 23–25 remittances (`123,456.78`, `98,765.43`, `15,000.00`), Item 26 total remittances (`237,222.21`), Items 27 & 32 over-remittance (`-237,222.21`).

## E2E Suites (Linux)
- **BEFORE** (`canvas-1601fq-before-suite`, HTML): 3/3 pass (`setup-1601fq` 182 ms, `fill-1601fq` 16556 ms, `sheet-1601fq` 4260 ms)
- **AFTER** (`canvas-1601fq-suite`, Native Canvas): 4/4 pass (`setup-1601fq` 171 ms, `fill-1601fq` 16838 ms, `sheet-1601fq` 4160 ms, `guide-1601fq` 20997 ms)
- **Regressions**: `p718-suite` 2/2 pass, `p716-suite` 5/5 pass, `p716-other-suite` 2/2 pass

## Visual Comparison (Sheet-only `compare -metric AE`)
| View | AE (5% fuzz) | AE (10% fuzz) | Pair |
|---|---:|---:|---|
| Fit | 198,281 | 165,709 | `pair-fit.png` |
| 100% Page 1 Top | 197,763 | 170,965 | `pair-100-p1-top.png` |
| 100% Page 1 Bottom | 143,248 | 120,923 | `pair-100-p1-bottom.png` |
| 100% Page 2 Top | 31,961 | 24,673 | `pair-100-p2-top.png` |

## 400% Boxed-Digit Crops
- `crop-p1-header.png` — Page 1 header (Year/Quarter/Amended/Sheets)
- `crop-p1-tin-rdo.png` — Page 1 Part I (TIN/RDO/Name/Address)
- `crop-p1-part2-remit.png` — Page 1 Part II Items 23–27 (`123,456.78`, `98,765.43`, `15,000.00`, `237,222.21`, `-237,222.21`)
- `crop-p1-part2-total.png` — Page 1 Part II Items 28–32 (`-237,222.21`)
- `crop-p2-top.png` — Page 2 top (TIN/Agent Name/Schedule 1)

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and verified `canvas-1601fq-suite` on Linux (4/4 pass). BIR Form 1601FQ has no editable splittable plain-text box ≥ 15.55 pt:
- Tax Agent Accreditation No. (`txtTaxAgentNo`, `p1c190`): `"kind": "hidden"` under `"1601FQ"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Issue (`txtDateIssue`, `p1c192`): `"kind": "hidden"` under `"1601FQ"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Expiry (`txtDateExpiry`, `p1c194`): `"kind": "hidden"` under `"1601FQ"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
