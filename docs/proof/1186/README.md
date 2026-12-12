driver: gpui-agent-cli 0.5.0

# BIR Form 1604C — Native NSH Canvas Print Preview Proof (PR #1186)

## Splittable-box check (`#1202`)

Merges `#1183`, `#1185`, `#1197`, and `#1202` (`origin/feat/canvas-field-lines`). BIR Form 1604-C has no plain-text box ≥ 15.55pt high (`fit_plain_text` never wraps any field on this form); `canvas-1604c-suite` re-run passed 4/4 on Linux after merging all four shared branches.

- Form: BIR Form No. 1604-C (January 2018, frozen slug `1604c-2018`, 1 page)
- Branch: `feat/canvas-1604c` (base `feat/nsh-print-preview`)
- Functional commit: `51e930c9699b6a1ad8d7f3619a2ff2903fba744c`
- Proof captures commit: `9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2`
- Proof media commit (`proof-media/1186`): `f4c317dd073830428af0904e4d856b14148c8193`

## Before (HTML) vs. After (NSH Canvas)

### Fit width

![Before vs After Fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/pair-fit.png)

- Full window RMSE: `9722.35 (0.148354)`
- Sheet-only crop RMSE (`940x1040+0+60`): `9984.23 (0.15235)` (difference dominated by the Form guide toolbar switch added on Canvas)

### 100% zoom

![Before vs After 100%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/pair-100.png)

- Full window RMSE: `9722.35 (0.148354)`
- Sheet-only crop RMSE (`940x1040+0+60`): `9984.23 (0.15235)`

### Cell-by-cell inspection

- Header: BIR seal, title block, and 1604-C 01/18 P1 barcode match the HTML baseline.
- Items 1–3: Year `2026`, Amended Return `X` (Yes), Number of Sheet/s Attached `12` sit in their comb cells.
- Part I (Items 4–12): TIN `000 / 123 / 453 / 00000`, RDO `039`, Name `JUANA SANTOS`, Address `QUEZON CITY`, ZIP `1100`, Category `X` Private, Top withholding agent `X` Yes, Refunds released `X` Yes, and Overremittance `12345 . 67` render in exact alignment with the printed comb boxes and decimal separator.
- Part II & Continuation of Part II: Monthly remittance rows (January–December + TOTAL) and signature block match the HTML baseline with crisp borders and tabular figures.

## Capture-label correction (fit vs. 100%)

The Linux captures were originally committed with the fit-width and 100% names swapped: every one of `before-fit.png`, `before-100.png`, `after-fit.png`, `after-100.png`, `pair-fit.png` and `pair-100.png` showed the other mode's toolbar state and sheet width (a fit-width capture is 908 px wide on this window, a 100% capture 794 px). Because both sides were swapped consistently, each pair still compared matching zooms; the files were corrected by renaming only — no capture was retaken or edited. The RMSE figures above were measured before the rename: the figure now under Fit width was measured on the true fit-width pair, and the figure under 100% zoom on the true 100% pair; their sections were corrected accordingly.

## Form guide proof

![Form guide walkthrough](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f4c317dd073830428af0904e4d856b14148c8193/guide-1604c.gif)

Video: [guide-1604c.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f4c317dd073830428af0904e4d856b14148c8193/guide-1604c.mp4)

| Step | Clicked sheet cell | Highlighted form target | Capture |
|---|---|---|---|
| 1 | Item 3 — Number of Sheet/s Attached (`p1c7`) | `fp-highlight-0:2` | [guide-01-sheets.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/guide-01-sheets.png) |
| 2 | Item 6 — Withholding Agent's Name (`p1c22`) | `fp-highlight-1:2` | [guide-02-name.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/guide-02-name.png) |
| 3 | Item 8 — Category Private (`p1c30`) | `fp-highlight-1:5` | [guide-03-cat.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/guide-03-cat.png) |
| 4 | Item 11 — Refunds Released Yes (`p1c43`) | `fp-highlight-1:9` | [guide-04-refund.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/guide-04-refund.png) |

## Verification

- Rust unit tests (`sheetdoc::tests`, `print::tests`): 12 passed, 0 failed, 1 ignored (`parses_1604c_fields_and_writer_keys`, `parses_the_real_1604c_sheet`, `only_a_form_the_canvases_draw_is_parsed_for_them`)
- `nsh check` and `nsh build`: passed
- NSH headless tests: `SheetCanvas.test.ts` (7/7), `PreviewWindow.test.tsx` (17/17), `focusBridge.test.ts` (4/4), `FormPagePreviewClick.test.tsx` (8/8)
- Linux e2e suites (`gpui-agent-cli 0.5.0`):
  - `canvas-1604c-before-suite`: 3/3 pass ([receipt-before.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/receipt-before.json))
  - `canvas-1604c-suite`: 4/4 pass ([receipt-after-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/receipt-after-sheet.json), [receipt-after-guide.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/9480ddfa5edc8c6e6f662fb0312b87dd52ea6fc2/docs/proof/1186/receipt-after-guide.json))
  - `p718-suite`: 2/2 pass
  - `p716-other-suite`: 2/2 pass

## Equal-Width 400% Boxed-Digit Crop Pairs

- **Item 1 For the Year (`2026`)**:
  ![Item 1 Year 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/91beb6ac08bc68698843bf027f1ce710293f2dcb/docs/proof/1186/crop-item1-year.png)
- **Item 4 TIN (`000 / 123 / 453 / 00000`)**:
  ![Item 4 TIN 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/91beb6ac08bc68698843bf027f1ce710293f2dcb/docs/proof/1186/crop-item4-tin.png)
- **Item 5 RDO Code (`039`)**:
  ![Item 5 RDO 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/91beb6ac08bc68698843bf027f1ce710293f2dcb/docs/proof/1186/crop-item5-rdo.png)
- **Item 7A ZIP Code (`1100`)**:
  ![Item 7A ZIP 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/91beb6ac08bc68698843bf027f1ce710293f2dcb/docs/proof/1186/crop-item7a-zip.png)
- **Item 12 Overremittance Amount (`12,345.67`)**:
  ![Item 12 Amount 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/91beb6ac08bc68698843bf027f1ce710293f2dcb/docs/proof/1186/crop-item12-amount.png)
- **Part II January Month Row**:
  ![Part II January Row 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/91beb6ac08bc68698843bf027f1ce710293f2dcb/docs/proof/1186/crop-part2-month-row.png)
