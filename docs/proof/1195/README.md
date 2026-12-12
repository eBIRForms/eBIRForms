driver: gpui-agent-cli 0.5.0

# BIR Form 1707-A — Native NSH Canvas Print Preview Proof (#1195)

## Splittable-box proof (`#1202`)

Merges `#1202` (`origin/feat/canvas-field-lines`). Schedule 1 row 1 (B) Name of Corporate Stock (`p2c16`, `frm1707Av2021:txtS1C2NameOfCorporateStockI1`, `259.2 × 19.2pt`) is filled with `"PHILIPPINE NATIONAL INDUSTRIAL AND REALTY HOLDINGS CORPORATION"`.

![1707A Schedule 1 p2c16 HTML beside Canvas (400%)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/242f346abc07eb6f2b6bbf2cefea31368ca749ba/docs/proof/1195/crop-split-sched1-stock.png)

- **Form**: BIR Form 1707-A (April 2021 ENCS, 2 printed pages, slug `1707a-2021`)
- **Base**: `feat/nsh-print-preview` (`2f2e92e65`) + parser/canvas PR `#1197` (`feat/canvas-parser-word-spacing`, `5fba8fea8`)
- **Suites (Linux)**:
  - `canvas-1707a-before-suite`: **3/3 pass** (`setup-1707a`, `fill-1707a`, `sheet-1707a`; macOS variant `canvas-1707a-sheet-macos-web.json` configured)
  - `canvas-1707a-suite`: **4/4 pass** (`setup-1707a`, `fill-1707a`, `sheet-1707a`, `guide-1707a`)
  - `p718-suite`: **2/2 pass**
  - `p716-other-suite`: **2/2 pass**
- **Rust unit tests**: `parses_1707a_whole_with_filled_values`, `only_a_form_the_canvases_draw_is_parsed_for_them`, `parses_word_spacing_on_caption_and_field_runs`, and all `sheetdoc::tests` pass.
- **Filled non-zero centavo amounts**: Schedule 1 row 1 (`AYALA LAND INC.`: Selling Price `2,345,678.90`, Cost `1,111,111.01`, Capital Gains `1,234,567.89`, Tax Paid `45,678.90`), feeding Part II Items 13 & 15 (`1,234,567.89`), Item 17 (`185,185.18`), Items 18A & 18C (`45,678.90`), and Items 19 & 21 (`139,506.28`).

## Side-by-side before (HTML) vs after (Canvas)

- Fit width (RMSE `0.1290`):
  ![Fit width pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/pair-fit.png)
- 100% zoom — Page 1 (RMSE `0.1448`):
  ![100% Page 1 pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/pair-100-p1.png)
- 100% zoom — Page 2 (RMSE `0.0684`):
  ![100% Page 2 pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/pair-100-p2.png)

## 400% equal-width boxed-digit crop pairs (Page 1 & Page 2)

Every boxed digit row matches HTML placement and slot alignment:

- Items 2–5 (Year Ended `12/31/2026`, Amended `Yes`, Sheets `04`, ATC `II030`):
  ![Items 2-5](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p1-date-sheets-atc.png)
- Item 6 TIN (`000-123-453-00000`, branch code `0 0 0 0 0` fixed via `#1197`) & Item 7 RDO (`039`):
  ![TIN & RDO](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p1-tin-rdo.png)
- Item 9A ZIP Code (`1100`):
  ![ZIP](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p1-zip.png)
- Item 10 Contact Number (`09171234567`):
  ![Contact](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p1-contact.png)
- Part II Amounts (Items 13–17: `1,234,567.89`, `15%`, `185,185.18`):
  ![Part II 13-17](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p1-amounts-13-17.png)
- Part II Credits & Total Payable (Items 18A–21: `45,678.90`, `139,506.28`):
  ![Part II 18A-21](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p1-amounts-18a-21.png)
- Page 2 Header TIN (`00012345300000`) & Name (`JUANA SANTOS`):
  ![Page 2 TIN & Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p2-tin-name.png)
- Page 2 Schedule 1 Row 1 & Totals (`AYALA LAND INC.`, `2,345,678.90`, `1,111,111.01`, `1,234,567.89`, `45,678.90`):
  ![Page 2 Schedule 1](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p2-sched1-row1.png)

- Page 1 Items 8, 10, 18C captions (`Seller's Name (`, `Contact Number (`, `Total Tax Credits/Payments (`):
  ![Page 1 Captions 8, 10, 18C](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/crop-p1-captions-8-10-18c.png)

## Form guide captures

- Page 2 Schedule 1 row 1 (`p2c16`):
  ![Guide P2 Stock](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/guide-01-p2-stock.png)
- Page 1 Item 4 Sheets (`p1c12`):
  ![Guide Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/guide-02-sheets.png)
- Page 1 Item 8 Seller's Name (`p1c32`):
  ![Guide Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/guide-03-name.png)
- Page 1 Item 13 Total Capital Gains (`p1c46`):
  ![Guide Gains](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/guide-04-gains.png)

## Receipts

- [Before sheet receipt](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/receipt-before-sheet.json)
- [After sheet receipt](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/receipt-after-sheet.json)
- [After guide receipt](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ad3713545565f819635bf18b7ed16bf55f8ca81a/docs/proof/1195/receipt-after-guide.json)
