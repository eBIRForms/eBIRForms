driver: gpui-agent-cli 0.5.0

# BIR Form 1706 — NSH Canvas Print Preview Proof (#1206)

Merges `#1183` (`feat/canvas-parser-insets-and-paths`) and `#1202` (`feat/canvas-field-lines`).

## Splittable plain-text boxes (>= 15.55pt inner height)

BIR Form 1706 has no editable plain-text box with inner height >= 15.55pt:
- Tax Agent Accreditation No. / Attorney's Roll No. (no writer key, `p1c132`, `117.0 x 19.6pt`): listed in `html-frozen/1706-2018/writer-cells.json` `not_joined_cells` (`"no layout key matches this printed item (signature, tax agent, Part III payment, additional seller/buyer rows, or Schedule 2/3 extras)"`), not in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Issue (no writer key, `p1c134`, `97.0 x 19.6pt`): listed in `html-frozen/1706-2018/writer-cells.json` `not_joined_cells` (`"no layout key matches this printed item (signature, tax agent, Part III payment, additional seller/buyer rows, or Schedule 2/3 extras)"`), not in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Expiry Date (no writer key, `p1c136`, `99.1 x 19.6pt`): listed in `html-frozen/1706-2018/writer-cells.json` `not_joined_cells` (`"no layout key matches this printed item (signature, tax agent, Part III payment, additional seller/buyer rows, or Schedule 2/3 extras)"`), not in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Schedule 3 computation text line (no writer key, `p2c121`, `285.6 x 32.5pt`): listed in `html-frozen/1706-2018/writer-cells.json` `not_joined_cells` (`"Schedule 3 computation text line: no layout key"`), not in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.

## Linux suites

- `canvas-1706-before-suite`: 3/3 pass (HTML baseline, with `canvas-1706-sheet-macos-web.json`)
- `canvas-1706-suite`: 4/4 pass (Canvas preview + Form guide across pages 1 and 2)
- `p718-suite`: 2/2 pass
- `p716-other-suite`: 2/2 pass

## Before vs After (HTML vs Canvas)

![Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/pair-fit.png)
![Page 1 100%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/pair-100-p1.png)
![Page 2 100%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/pair-100-p2.png)

## 400% equal-width boxed-digit crops

![Items 1-2 Date and Amended](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/crop-p1-date.png)
![Item 4 Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/crop-p1-sheets.png)
![Item 5 RDO Code](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/crop-p1-rdo.png)
![Part II Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/crop-p1-amounts.png)
![Schedule 1 FMV Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/crop-p2-sched1-fmv.png)
![Schedule 4 Taxable Base](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/crop-p2-sched4.png)

## Form guide

![Form guide Item 1 Date](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/guide-date.png)
![Form guide Item 4 Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/guide-sheets.png)
![Form guide Page 2 Schedule 1 Location](https://raw.githubusercontent.com/eBIRForms/eBIRForms/a8402d0af3ce0598f1a989cb8697515511b2aa6d/docs/proof/1206/guide-loc.png)
