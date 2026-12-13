driver: gpui-agent-cli 0.5.0

# BIR Form 2200-P native NSH Canvas preview proof

BIR Form 2200-P (January 2020 ENCS, 2 pages, 612pt x 936pt folio scaled to A4) renders on the shared native NSH Canvas preview when the document has no unread flow elements, with HTML web view fallback preserved for any other form or unread flow sheet.

## Verification (Linux)

- `cargo test --lib sheetdoc`: 16 passed, 0 failed, 1 pre-existing ignored (`dump_static_sheet`), including `parses_2200p_whole_with_filled_values` (`doc.unread == None`, 2 sheets, non-flow, `p2c85-i` wraps to `"BATAAN\nPORT"`).
- `just e2e linux canvas-2200p-before-suite`: 3/3 passed (HTML web view baseline).
- `just e2e linux canvas-2200p-suite`: 4/4 passed (`setup-2200p`, `fill-2200p`, `sheet-2200p`, `guide-2200p`).
- `just e2e linux p718-suite`: 2/2 passed (2551Q unchanged).
- `just e2e linux p716-suite`: 5/5 passed (2551Q preview toolbar, form guide, outline, and info unchanged).
- `just e2e linux p716-other-suite`: 2/2 passed (non-canvas HTML fallback unchanged).

## Filled demo values

- Item 3 (`frm2200P:txtPg1I3NoSheets`): `4`
- Item 17A (`frm2200P:txtPg1P3I17ABalCarriedOver`): `123456.78`
- Item 17B (`frm2200P:txtPg1P3I17BCredExciseTax`): `23456.78` (computed Item 17C `146,913.56`, Items 18/20/22/24 `-146,913.56`)
- Schedule 1 Place of Removal rows 1-5: `CEBU`, `CAVITE`, `DAVAO`, `SUBIC`, and `BATAAN PORT` in XP050 (`frm2200P:txtSched1PlaceOfRemoval5`, `p2c85`, `43.44pt x 18.84pt`)

## Splittable plain-text boxes (>= 15.55pt inner height)

- **Tested editable box**: Schedule 1 XP050 Place of Removal (`frm2200P:txtSched1PlaceOfRemoval5`, `p2c85`, `43.44pt x 18.84pt`): typed `"BATAAN PORT"`, which wraps onto two lines (`"BATAAN"` / `"PORT"`) in both HTML web view and native NSH Canvas (`crop-split-sched1-xp050.png`).
- **Non-editable Page 1 boxes**:
  - Tax Agent Accreditation No. (`frm2200P:txtPg1Pt4TaxAcredNo`, `p1c95`): `"kind": "hidden"` in `forms/schema-overrides.json` (official control disabled at load and never written by the field map), filed blank.
  - Date of Issue (`frm2200P:txtPg1Pt4DateOfIssue`, `p1c97`): `"kind": "hidden"` in `forms/schema-overrides.json` (official control disabled at load and never written by the field map), filed blank.
  - Date of Expiry (`frm2200P:txtPg1Pt4DateOfExpiry`, `p1c99`): `"kind": "hidden"` in `forms/schema-overrides.json` (official control disabled at load and never written by the field map), filed blank.
  - Signature blocks (`p1c91`, `p1c92`): unmapped in `html-frozen/2200p-2020/writer-cells.json`, filed blank.

## Side-by-side pairs and crops

- `pair-fit.png`: Fit-to-window HTML web view vs native NSH Canvas.
- `pair-100-p1.png`: Page 1 at 100%, HTML web view vs native NSH Canvas.
- `pair-100-p2.png`: Page 2 at 100%, HTML web view vs native NSH Canvas.
- `crop-split-sched1-xp050.png`: 400% equal-scale crop of `p2c85` (`"BATAAN"` / `"PORT"`).
- `crop-header-barcode.png`: 200% equal-scale crop of Page 1 header, seal, and barcode.
- `crop-part3-amounts.png`: 300% equal-scale crop of Part III boxed-digit centavo amounts.
- `crop-part4-bottom.png`: 200% equal-scale crop of Part IV and accreditation strip.
- `guide-sheets.png`, `guide-17a.png`: Form guide clicks on Page 1 Items 3 and 17A highlighting the matching form fields.
