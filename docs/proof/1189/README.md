driver: gpui-agent-cli 0.5.0

# Proof — BIR Form 1600WP on the native canvas (PR #1189)

- **Branch**: `feat/canvas-1600wp` (based on `feat/nsh-print-preview` at `2f2e92e6521bd78163478048d2d03804d5253be9`)
- **Parser PRs merged**: `#1183` (`feat/canvas-parser-insets-and-paths`), `#1185` (`feat/canvas-parser-cell-chrome`)
- **Before binary**: `2f2e92e6` (`canvas-1600wp-before-suite`, HTML preview)
- **After binary**: `761cedfe` (`canvas-1600wp-suite`, native NSH Canvas preview)
- **Media branch**: `proof-media/1189` at `3bae08408383db4df0d5f532b4941315c1319ea9` (GIF + MP4 only)

## E2E suites

### BEFORE (`canvas-1600wp-before-suite`, App `2f2e92e6`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-1600wp` | pass | 166 |
| 2 | `fill-1600wp` | pass | 7116 |
| 3 | `sheet-1600wp` | pass | 3069 |

Receipt: [before-report.md](before-report.md)

### AFTER (`canvas-1600wp-suite`, App `761cedfe`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-1600wp` | pass | 183 |
| 2 | `fill-1600wp` | pass | 7127 |
| 3 | `sheet-1600wp` | pass | 3066 |
| 4 | `guide-1600wp` | pass | 20548 |

Receipt: [after-report.md](after-report.md)

### Regression suites (App `761cedfe`)

| suite | result | recipes | receipt |
|---|---|---|---|
| `p718-suite` | pass | 2/2 | [p718-report.md](p718-report.md) |
| `p716-suite` | pass | 5/5 | [p716-report.md](p716-report.md) |
| `p716-other-suite` | pass | 2/2 | [p716-other-report.md](p716-other-report.md) |

## Before / After pairs (HTML left, Canvas right)

| View | Sheet-only `compare -metric AE` (5% / 10% fuzz) | Pair |
|---|---:|---|
| Fit width | 222,158 / 191,148 | ![Fit width pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/pair-fit.png) |
| 100% page 1 top | 205,730 / 185,926 | ![100% top pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/pair-100-p1-top.png) |
| 100% page 1 bottom | 192,237 / 173,601 | ![100% bottom pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/pair-100-p1-bottom.png) |

## Form guide proof (4 distinct cell kinds)

| Cell | Kind | Highlight ID | Screenshot |
|---|---|---|---|
| Item 2 Amended Return (`Yes`) | checkbox | `fp-highlight-0:1` | ![Amended](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/guide-amended.png) |
| Item 3 No. of Sheets Attached | comb | `fp-highlight-0:2` | ![Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/guide-sheets.png) |
| Item 8 Withholding Agent's Name | text | `fp-highlight-1:3` | ![Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/guide-name.png) |
| Item 15A Surcharge | money | `fp-highlight-2:4` | ![Item 15A](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/guide-tax15a.png) |

## 400% boxed-digit crop pairs (HTML above, Canvas below)

Every digit sits in its group with none under a separator. Items 1, 3, 6, 10, 12–16, and the Attachment period dates match HTML tick-for-tick. On Item 5 TIN and the Attachment Withholding Agent TIN, `html-frozen/1600wp-2010/index.html` defines `linear-gradient(#000,#000) right bottom / 0.72pt 5.76pt no-repeat` ticks on `.s` slots; Canvas draws them (via #1185) while the Linux HTML picture drops them at 100% zoom.

- [Header dates & sheets (Items 1–4)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/crop-header-dates.png)
- [TIN & RDO (Items 5–7)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/crop-tin-rdo.png)
- [ZIP code (Items 9–11)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/crop-zip.png)
- [Amounts (Items 12–16)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/crop-amounts.png)
- [Attachment dates & Withholding Agent TIN](https://raw.githubusercontent.com/eBIRForms/eBIRForms/cd6e01e2f86d352b4e1f1fbc02c32b93ee4040a3/docs/proof/1189/crop-att-tin.png)

## Tour media

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/3bae08408383db4df0d5f532b4941315c1319ea9/canvas-1600wp-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/3bae08408383db4df0d5f532b4941315c1319ea9/canvas-1600wp-tour.mp4)

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and `origin/feat/nsh-print-preview` (`91a317349`). With long values in Item 8 (`frm1600WP:txtTaxpayerName`, `p1c21`, `17.4 pt`) and Item 9 (`frm1600WP:txtAddress`, `p1c25`, `17.41 pt`), each value splits onto two lines at the box's own type size on both HTML and Canvas:

- **Item 8 (`crop-split-item8.png`)**: `JUANA SANTOS GENERAL MERCHANDISE TRADING AND INTEGRATED LOGISTICS SERVICES CORPORATION PHILIPPINES` / `INCORPORATED METRO MANILA BRANCH` — HTML and Canvas wrap identically onto two lines with zero clipping.
- **Item 9 (`crop-split-item9.png`)**: `UNIT 1408 FOURTEENTH FLOOR EAST TOWER EXCHANGE BUILDING COMMONWEALTH AVENUE DILIMAN` / `QUEZON CITY METRO MANILA PHILIPPINES` — HTML and Canvas wrap identically onto two lines with zero clipping.
- Re-verified on Linux: `canvas-1600wp-before-suite` 3/3 pass, `canvas-1600wp-suite` 4/4 pass, `p718-suite` 2/2 pass, `p716-other-suite` 2/2 pass.
