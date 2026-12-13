driver: gpui-agent-cli 0.5.0

# BIR Form 2200-T native NSH Canvas preview proof (PR #1230)

BIR Form 2200-T (January 2020 ENCS, 3 pages, 612pt x 936pt folio scaled to A4) renders on the shared native NSH Canvas preview when the document has no unread flow elements, with HTML web view fallback preserved for any other form or unread flow sheet.

Also fixes non-self-closing SVG rule tags (`<rect ...></rect>`, `<path ...></path>`, `<image ...></image>`) in `nsh/src/sheetdoc.rs` by pushing a `Kind::Other` frame when `!tag.ends_with("/>")` so closing `</rect>` tags in `html-frozen/2200t-2020/index.html` do not pop the enclosing page frame.

## Verification (Linux)

- `cargo test --lib sheetdoc`: 16 passed, 0 failed, 1 pre-existing ignored (`dump_static_sheet`), including `parses_2200t_whole_with_filled_values` (`doc.unread == None`, 3 sheets, non-flow).
- `just e2e linux canvas-2200t-before-suite`: 3/3 passed (HTML web view baseline).
- `just e2e linux canvas-2200t-suite`: 4/4 passed (`setup-2200t`, `fill-2200t`, `sheet-2200t`, `guide-2200t`).
- `just e2e linux p718-suite`: 2/2 passed (2551Q unchanged).
- `just e2e linux p716-suite`: 5/5 passed (2551Q preview toolbar, form guide, outline, and info unchanged).
- `just e2e linux p716-other-suite`: 2/2 passed (non-canvas HTML fallback unchanged).

## Filled demo values

- Item 3 (`frm2200Tv2020:txtSheets`): `4`
- Item 17A (`frm2200Tv2020:txtLess_Balance`): `123456.78`
- Item 17B (`frm2200Tv2020:txtLess_Excise`): `23456.78` (computed Item 17C `146,913.56`, Items 18/20/22/24 `-146,913.56`)

## Splittable plain-text boxes (>= 15.55pt inner height)

BIR Form 2200-T has no editable splittable plain-text box >= 15.55pt inner height:
- Signature blocks (`p1c91`, `p1c92`, `289.5 x 32.64pt`): unmapped in `html-frozen/2200t-2020/writer-cells.json` with no `forms/schema-overrides.json` entry, filed blank.
- Tax Agent Accreditation No. / Date of Issue / Date of Expiry (`p1c95` `159.27 x 18.96pt`, `p1c97` `86.88 x 18.96pt`, `p1c99` `86.78 x 18.96pt`): unmapped in `html-frozen/2200t-2020/writer-cells.json` with no `forms/schema-overrides.json` entry, filed blank.
- Schedule 1 numeric columns (`p2c296`-`p2c298`, `p3c95`-`p3c97`): numeric Export / Taxable / Due amount columns.

## Side-by-side pairs and crops

- `pair-fit.png`: Fit-to-window HTML web view vs native NSH Canvas.
- `pair-100-p1.png`: Page 1 at 100%, HTML web view vs native NSH Canvas.
- `pair-100-p2.png`: Page 2 at 100%, HTML web view vs native NSH Canvas.
- `pair-100-p3.png`: Page 3 at 100%, HTML web view vs native NSH Canvas.
- `crop-part3-amounts.png`: 300% equal-scale crop of Page 1 Part III boxed-digit centavo amounts.
- `crop-p3-lastpage.png`: 400% equal-scale crop of Page 3 (last page) header, TIN comb boxes, and Schedule 1 continuation.
- `guide-sheets.png`, `guide-17a.png`: Form guide clicks on Page 1 Items 3 and 17A highlighting the matching form fields.
