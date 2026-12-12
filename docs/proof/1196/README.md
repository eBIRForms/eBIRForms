driver: gpui-agent-cli 0.5.0

# Proof — BIR Form 1600VT on the native canvas (PR #1196)

- **Branch**: `feat/canvas-1600vt` (based on `feat/nsh-print-preview` at `2f2e92e6521bd78163478048d2d03804d5253be9`)
- **Parser PRs merged**: `#1183` (`feat/canvas-parser-insets-and-paths`), `#1185` (`feat/canvas-parser-cell-chrome`)
- **Before binary**: `2f2e92e6` (`canvas-1600vt-before-suite`, HTML preview)
- **After binary**: `c7f60ff0` (`canvas-1600vt-suite`, native NSH Canvas preview)
- **Media branch**: `proof-media/1196` at `5a048c8ff42af840d2a50ed8c394365e7ec9b0a1` (GIF + MP4 only)

## E2E suites

### BEFORE (`canvas-1600vt-before-suite`, App `2f2e92e6`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-1600vt` | pass | 228 |
| 2 | `fill-1600vt` | pass | 9018 |
| 3 | `sheet-1600vt` | pass | 4359 |

Receipt: [before-report.md](before-report.md)

### AFTER (`canvas-1600vt-suite`, App `c7f60ff0`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-1600vt` | pass | 169 |
| 2 | `fill-1600vt` | pass | 9118 |
| 3 | `sheet-1600vt` | pass | 4120 |
| 4 | `guide-1600vt` | pass | 20942 |

Receipt: [after-report.md](after-report.md)

### Regression suites (App `c7f60ff0`)

| suite | result | recipes | receipt |
|---|---|---|---|
| `p718-suite` | pass | 2/2 | [p718-report.md](p718-report.md) |
| `p716-suite` | pass | 5/5 | [p716-report.md](p716-report.md) |
| `p716-other-suite` | pass | 2/2 | [p716-other-report.md](p716-other-report.md) |

## Before / After pairs (HTML left, Canvas right)

| View | Sheet-only `compare -metric AE` (5% / 10% fuzz) | Pair |
|---|---:|---|
| Fit width | 193,583 / 163,005 | ![Fit width pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/pair-fit.png) |
| 100% page 1 top | 187,132 / 163,960 | ![100% p1 top pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/pair-100-p1-top.png) |
| 100% page 1 bottom / page 2 top | 138,709 / 117,582 | ![100% p1 bottom pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/pair-100-p1-bottom.png) |
| 100% page 2 Schedule 1 | 38,753 / 29,451 | ![100% p2 top pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/pair-100-p2-top.png) |

## Form guide proof (4 distinct cell kinds)

| Cell | Kind | Highlight ID | Screenshot |
|---|---|---|---|
| Item 2 Amended Return (`Yes`) | checkbox | `fp-highlight-0:1` | ![Amended](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/guide-amended.png) |
| Item 4 Number of Sheet/s Attached | comb | `fp-highlight-0:3` | ![Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/guide-sheets.png) |
| Item 7 Withholding Agent's Name | text | `fp-highlight-1:2` | ![Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/guide-name.png) |
| Item 19 Less: Taxes Remitted in Return Previously Filed | money | `fp-highlight-2:2` | ![Item 19](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/guide-remitted.png) |

## 400% boxed-digit crop pairs (HTML above, Canvas below)

Every digit, negative sign, separator, decimal dot, and comb tick matches HTML across both Page 1 and Page 2 — none under a separator, none extra, none missing.

- [Header month/year, amended, tax withheld & sheets (Items 1–4)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/crop-header-date.png)
- [TIN & RDO (Items 5–6)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/crop-tin-rdo.png)
- [ZIP code & Contact Number (Items 8A–10)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/crop-zip-tel.png)
- [Part II Amounts (Items 18–26, incl. negative overremittance)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/crop-amounts.png)
- [Page 2 TIN & Withholding Agent's Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d9da322b8268ce4f4dc378edf6d8ad214de82660/docs/proof/1196/crop-p2-tin.png)

## Tour media

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/5a048c8ff42af840d2a50ed8c394365e7ec9b0a1/canvas-1600vt-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/5a048c8ff42af840d2a50ed8c394365e7ec9b0a1/canvas-1600vt-tour.mp4)

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and re-ran `canvas-1600vt-suite` on Linux (4/4 pass). BIR Form 1600-VT has no editable splittable plain-text box ≥ 15.55 pt.
