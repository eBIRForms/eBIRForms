driver: gpui-agent-cli 0.5.0

# Proof — BIR Form 1603Q on the native canvas (PR #1190)

- **Branch**: `feat/canvas-1603q` (based on `feat/nsh-print-preview` at `2f2e92e6521bd78163478048d2d03804d5253be9`)
- **Parser PRs merged**: `#1183` (`feat/canvas-parser-insets-and-paths`), `#1185` (`feat/canvas-parser-cell-chrome`)
- **Before binary**: `2f2e92e6` (`canvas-1603q-before-suite`, HTML preview)
- **After binary**: `da2c4ecd` (`canvas-1603q-suite`, native NSH Canvas preview)
- **Media branch**: `proof-media/1190` at `c6f084b4e5ff9a7a49b32296fc32ea243aba9ab0` (GIF + MP4 only)

## E2E suites

### BEFORE (`canvas-1603q-before-suite`, App `2f2e92e6`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-1603q` | pass | 194 |
| 2 | `fill-1603q` | pass | 10150 |
| 3 | `sheet-1603q` | pass | 4315 |

Receipt: [before-report.md](before-report.md)

### AFTER (`canvas-1603q-suite`, App `da2c4ecd`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-1603q` | pass | 163 |
| 2 | `fill-1603q` | pass | 10262 |
| 3 | `sheet-1603q` | pass | 4032 |
| 4 | `guide-1603q` | pass | 20893 |

Receipt: [after-report.md](after-report.md)

### Regression suites (App `da2c4ecd`)

| suite | result | recipes | receipt |
|---|---|---|---|
| `p718-suite` | pass | 2/2 | [p718-report.md](p718-report.md) |
| `p716-suite` | pass | 5/5 | [p716-report.md](p716-report.md) |
| `p716-other-suite` | pass | 2/2 | [p716-other-report.md](p716-other-report.md) |

## Before / After pairs (HTML left, Canvas right)

| View | Sheet-only `compare -metric AE` (5% / 10% fuzz) | Pair |
|---|---:|---|
| Fit width | 180,493 / 155,412 | ![Fit width pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/pair-fit.png) |
| 100% page 1 top | 172,015 / 149,226 | ![100% p1 top pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/pair-100-p1-top.png) |
| 100% page 1 bottom / page 2 top | 132,643 / 109,828 | ![100% p1 bottom pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/pair-100-p1-bottom.png) |
| 100% page 2 Schedule 1 | 38,971 / 30,988 | ![100% p2 top pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/pair-100-p2-top.png) |

## Form guide proof (4 distinct cell kinds)

| Cell | Kind | Highlight ID | Screenshot |
|---|---|---|---|
| Item 3 Amended Return (`Yes`) | checkbox | `fp-highlight-0:2` | ![Amended](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/guide-amended.png) |
| Item 5 No. of Sheets Attached | comb | `fp-highlight-0:4` | ![Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/guide-sheets.png) |
| Item 8 Withholding Agent's Name | text | `fp-highlight-1:2` | ![Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/guide-name.png) |
| Item 15 Tax Remitted in Return Previously Filed | money | `fp-highlight-2:1` | ![Item 15](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/guide-tax15.png) |

## 400% boxed-digit crop pairs (HTML above, Canvas below)

Every digit, separator, decimal dot, and comb tick matches HTML across both Page 1 and Page 2 — none under a separator, none extra, none missing.

- [Header year, quarter, amended & sheets (Items 1–5)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/crop-header-year.png)
- [TIN & RDO (Items 6–7)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/crop-tin-rdo.png)
- [ZIP code & Contact Number (Items 9A–11)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/crop-zip-tel.png)
- [Part II Amounts (Items 14–23)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/crop-amounts.png)
- [Page 2 TIN & Withholding Agent's Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/crop-p2-tin.png)
- [Page 2 Schedule 1 Amounts (Items 1–3)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/acf2d72905b60385633e3a5083e6fe302b2405a4/docs/proof/1190/crop-p2-sched1.png)

## Tour media

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/c6f084b4e5ff9a7a49b32296fc32ea243aba9ab0/canvas-1603q-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/c6f084b4e5ff9a7a49b32296fc32ea243aba9ab0/canvas-1603q-tour.mp4)

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and re-ran `canvas-1603q-suite` on Linux (4/4 pass). BIR Form 1603Q has no editable splittable plain-text box ≥ 15.55 pt (every other ≥ 15.55 pt box on the sheet is a character comb):

- Tax Agent Accreditation No./ Attorney's Roll No. (`txtTaxAgentNo`, `p1c102`): `"kind": "hidden"` under `"1603Q"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Issue (`txtDateIssue`, `p1c104`): `"kind": "hidden"` under `"1603Q"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Expiry (`txtDateExpiry`, `p1c106`): `"kind": "hidden"` under `"1603Q"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.

## macOS

The macOS proof is in `macos/README.md`. The Linux and macOS captures were taken a day apart, so the interest line — and the totals that include it — differ by exactly one day of interest: item 20 Interest is 2,219.18 on Linux vs 2,229.04 on macOS, a difference of 9.86 = 30,000 × 12% / 365. Each system's own web and canvas pair agrees.
