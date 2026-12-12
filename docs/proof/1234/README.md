driver: gpui-agent-cli 0.5.0

# BIR Form 1701Q — Native NSH Canvas Print Preview Proof (#1234)

## Summary
- Enabled `1701Q` (2 pages, `1701q-2018`) in `CANVAS_FORMS` (`nsh/src/print.rs`).
- Added whole-document parser test `parses_1701q_whole_with_filled_values` (`nsh/src/sheetdoc.rs`), verifying `unread == None`, 2 sheets, `!flow`, and 1 page per sheet on a filled `1701q-2018` return.
- Added non-overflowing e2e recipes `canvas-1701q-before-suite.json`, `canvas-1701q-suite.json`, `canvas-1701q-fill.json`, `canvas-1701q-sheet.json`, and `canvas-1701q-guide.json`.
- Updated `p716-other-suite.json` and `p716-other.json` so an overflowing value takes the HTML path: a comment-free invented overflowing address produces a 3-page document with a continuation page (`print-info-summary` = `"A4 · 3 pages · Folio sheet at 88%"`) and `print-form-guide` absent.
- Splittable two-line text box check: none editable on `1701q-2018` — every join cell with height >= 14pt in `html-frozen/1701q-2018/index.html` is `data-field-kind="comb"`, and the non-comb specify boxes (`p2c148`, `p2c150`, `p2c152`) are single-line (`12.13–12.27pt`).

## Verification (Linux)
- `cargo test --lib sheetdoc`: 16 passed, 0 failed, 1 pre-existing ignored (`dump_static_sheet`), including `parses_1701q_whole_with_filled_values`.
- `just e2e check canvas-1701q-suite`: 4 recipes, 4 files validated by `gpui-agent-cli 0.5.0`, 0 problems.
- `just e2e check p716-other-suite`: 2 recipes, 2 files validated by `gpui-agent-cli 0.5.0`, 0 problems.
- `just e2e linux canvas-1701q-before-suite`: 3/3 passed (`setup-1701q`, `fill-1701q`, `sheet-1701q`).
- `just e2e linux canvas-1701q-suite`: 4/4 passed (`setup-1701q`, `fill-1701q`, `sheet-1701q`, `guide-1701q`).
- `just e2e linux p716-other-suite`: 2/2 passed (`setup-other-form`, `other-form`, proving `print-form-guide` absent and `print-info-summary` `"A4 · 3 pages · Folio sheet at 88%"`).
- `just e2e linux p718-suite`: 2/2 passed.
- `just e2e linux p716-suite`: 5/5 passed.

## Pictures
- `pair-fit.png` — Fit view (WebView HTML before vs Native NSH Canvas after).
- `pair-100-p1.png` — Page 1 at 100% (WebView HTML before vs Native NSH Canvas after).
- `pair-100-p2.png` — Page 2 at 100% (WebView HTML before vs Native NSH Canvas after).
- `crop-p2-lastpage.png` — Page 2 Schedule I equal-scale 400% crop (WebView HTML before vs Native NSH Canvas after).
- `guide-p1-sheets.png` — Form guide active on Page 1 (`p1c8` -> `fp-highlight-0:3`).
- `guide-p2-other-credits.png` — Form guide active on Page 2 (`p2c152` -> `fp-fieldhighlight-frm1701q:txt61Desc`).
- `guide-p2-item36a.png` — Form guide active on Page 2 peso-join amount cell (`p2c14` -> `fp-fieldhighlight-frm1701q:txt36A`).
