driver: gpui-agent-cli 0.5.0

# BIR Form 2200-M Canvas Print Preview Proof (PR #1207)

Linux before/after proof for BIR Form 2200-M (January 2018 ENCS v2, 2 pages).

## Suites
- `canvas-2200m-before-suite` (HTML baseline): 3/3 pass
- `canvas-2200m-suite` (Canvas + Form guide): 4/4 pass
- `p718-suite`: 2/2 pass; `p716-other-suite`: 2/2 pass
- `cargo test --lib sheetdoc`: 15 passed, 1 ignored (`parses_2200m_whole_with_filled_values`)

## Splittable plain-text box (400%, HTML beside Canvas)
- Schedule 1 row 1 Place of Removal (`frm2200M:txtSched1_PlaceOfRemoval1`, `p2c23`, `101.5 x 26.2pt`): value `"NORTHERN LUZON MINERAL ZONE"` wraps to two lines (`"NORTHERN LUZON"` / `"MINERAL ZONE"`) in both HTML and Canvas.

![Schedule 1 Row 1 Place of Removal 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/crop-split-sched1-place.png)

## Full-page comparisons
![Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/pair-fit.png)
![100% Page 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/pair-100-p1.png)
![100% Page 2](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/pair-100-p2.png)

## 400% boxed-digit and amount crops
![Items 1-3 Date, Amended, Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/crop-p1-date-sheets.png)
![Items 4-5 TIN and RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/crop-p1-tin-rdo.png)
![Item 7A ZIP](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/crop-p1-zip.png)
![Part III Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/crop-p1-amounts.png)
![Schedule 1 Rows 1-2 Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/crop-p2-sched1.png)

## Form guide
![Guide Date](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/guide-date.png)
![Guide Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b7d082780e0ece774862897aaf7ae3cad2519175/docs/proof/1207/guide-sheets.png)
