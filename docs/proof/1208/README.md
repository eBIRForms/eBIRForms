driver: gpui-agent-cli 0.5.0

# BIR Form 1800 Canvas Print Preview Proof (PR #1208)

Linux before/after proof for BIR Form 1800 (Donor's Tax Return, January 2018 ENCS, 2 pages).

## Suites
- `canvas-1800-before-suite` (HTML baseline): 3/3 pass
- `canvas-1800-suite` (Canvas + Form guide): 4/4 pass
- `p718-suite`: 2/2 pass; `p716-other-suite`: 2/2 pass
- `cargo test --lib sheetdoc`: 15 passed, 1 ignored (`parses_1800_whole_with_filled_values`)

## Splittable plain-text box (400%, HTML beside Canvas)
- Part IV Item 28 Deduction Description (`frm1800v2018:txtDeductionTitle28`, `p2c22`, `365.7 x 18.0pt`): value `"MORTGAGE ENCUMBRANCE ASSUMED BY DONEE ON REAL PROPERTY LOCATED IN QUEZON CITY METRO MANILA"` wraps to two lines in both HTML and Canvas.

![Item 28 Deduction Description 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/crop-split-deduction28.png)

## Full-page comparisons
![Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/pair-fit.png)
![100% Page 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/pair-100-p1.png)
![100% Page 2](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/pair-100-p2.png)

## 400% boxed-digit and amount crops
![Items 1-4 Header](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/crop-p1-header.png)
![Items 5-6 TIN and RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/crop-p1-tin-rdo.png)
![Item 8A ZIP](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/crop-p1-zip.png)
![Part II Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/crop-p1-amounts.png)
![Part IV Amounts](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/crop-p2-amounts.png)

## Form guide
![Guide Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/dc88fed46cdbad076943bb8d395ea26195019f1d/docs/proof/1208/guide-sheets.png)
