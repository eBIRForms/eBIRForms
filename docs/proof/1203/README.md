# PR #1203 — BIR Form 1604F Native Canvas Print Preview

- **Branch**: `feat/canvas-1604f` (base `feat/nsh-print-preview` at `2f2e92e65`)
- **Parser / Canvas PRs merged**: #1183 (`feat/canvas-parser-insets-and-paths`), #1185 (`feat/canvas-parser-cell-chrome`), #1202 (`feat/canvas-field-lines`)
- **Before binary**: `2f2e92e6` (HTML/WebView preview)
- **After binary**: `15734a21` (Native NSH Canvas preview)

## Linux E2E Runs

- **BEFORE** (`canvas-1604f-before-suite`, 3/3 pass): [linux-before-report.md](linux-before-report.md)
- **AFTER** (`canvas-1604f-suite`, 4/4 pass): [linux-after-report.md](linux-after-report.md)
- **Regression suites**: `p718-suite` 2/2 pass, `p716-suite` 5/5 pass, `p716-other-suite` 2/2 pass.

## Before / After Pairs (HTML left, Canvas right)

| View | Sheet-only AE (5% / 10% fuzz) | Pair |
|---|---:|---|
| Fit | 174,682 / 149,879 | ![pair-fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/pair-fit.png) |
| 100% Page 1 top | 176,474 / 158,633 | ![pair-100-p1-top](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/pair-100-p1-top.png) |
| 100% Page 1 bottom | 158,338 / 134,975 | ![pair-100-p1-bottom](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/pair-100-p1-bottom.png) |
| 100% Page 2 top | 74,963 / 59,139 | ![pair-100-p2-top](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/pair-100-p2-top.png) |

## 400% Two-Line Split Crop (#1202, HTML left, Canvas right)

- **Box**: Schedule 1, 1st Quarter TRA/eROR/eAR Number (`p1c49`, `frm1604f:txtSched1TRA1`, `24.6pt` high)
- **Value**: `EROR 2026-0012345678 QUEZON CITY`
- **Observation**: Both HTML and Canvas wrap the value identically onto two lines (`EROR 2026-0012345678` / `QUEZON CITY`) at the same line height and position with zero clipping.

![crop-split-sched1-tra1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/crop-split-sched1-tra1.png)

## 400% Boxed-Digit Crops (HTML above, Canvas below)

- Header (Year, Amended, Sheets): ![crop-header-year-sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/crop-header-year-sheets.png)
- TIN and RDO: ![crop-tin-rdo](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/crop-tin-rdo.png)
- ZIP Code: ![crop-zip](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/crop-zip.png)
- Schedule 1 Amounts & Totals: ![crop-sched1-amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/crop-sched1-amounts.png)
- Page 2 TIN & Taxpayer Name: ![crop-p2-tin-name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ec1be54c4634683f4850e441c12926015a8f05f7/docs/proof/1203/linux/crop-p2-tin-name.png)

## Form-Guide Walkthrough

![walkthrough](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b78d7952d85dd0aac4f0cc559b3155a11ff31e58/walkthrough.gif)
([MP4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b78d7952d85dd0aac4f0cc559b3155a11ff31e58/walkthrough.mp4))
