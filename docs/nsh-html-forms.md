# Migrating frozen HTML sheets to native NSH drawing

BIR Form 2551Q's print preview no longer needs a web view to show a filled
sheet. The same static HTML the preview always generated is parsed in Rust and
painted with an NSH `<Canvas>` (pull request #1160). Every other form still
shows the HTML preview, and that path stays. This page is the recipe for the
remaining forms.

## What moved and what did not

- **Moved:** the preview's pixels. `Print.sheet_doc(key)` returns the sheet as
  drawing ops (rules, captions, field values, all in points); `SheetCanvas`
  paints them. No HTML layout engine, no WebView, works on every platform.
- **Not moved:** the PDF and the printed page. Save as PDF / Print still go
  through the platform's web engine on the same static HTML — they are
  pixel-identical by construction and were left alone.
- **Not this guide:** the interactive form screens (`nsh/screens/form/`) are a
  separate, already-native engine. This covers only the frozen *print sheet*
  HTML in `html-frozen/` and what `bir-app-api` emits for preview/PDF.

## The pipeline

```
bir-app-api  print_sheet::prepare_html_for + static_html::staticize
      |  (unchanged: per-form HTML, CSS overrides, base64-inlined images)
      v
   static HTML string  (the same one the WebView path loads)
      |  nsh/src/sheetdoc.rs :: parse
      v
   SheetDoc { sheets: Vec<SheetPaper> }   — points end to end
      |  print.rs :: sheet_document  ->  JsObject wire types
      v
   Print.sheet_doc(key)  ->  SheetDocument (TS)
      |  screens/print/PreviewWindow.tsx (revision-tracked, like sheets())
      v
   SheetCanvas.tsx  ->  <Canvas> fillRect / drawImage / fillText
```

## File map

| File | Role |
|---|---|
| `nsh/src/sheetdoc.rs` | Hand-written HTML parser -> `SheetDoc`. Unit tests incl. a real 1604C sheet. |
| `nsh/src/print.rs` | `SheetDocument`/`SheetPaper`/`SheetFormPage`/`SheetRule`/`SheetText` wire types; `Print.sheet_doc(key)` next to `sheets()`/`drawsSheets()`; `sheet_document_for`, the canvas gate: the form (`CANVAS_FORMS`; a form not in it is never parsed), then the document (one the canvases cannot draw whole, see Known gaps). Either way the document has no sheets. `Print.sheet_page(key)` is the document's page as it is now, for a web view that starts late. |
| `nsh/screens/print/SheetCanvas.tsx` | `<Canvas>` per sheet; `SHEET_PT` = 4/3 (sheet pt 1/72in -> canvas unit 1/96in). |
| `nsh/screens/print/PreviewWindow.tsx` | Decides from the first `sheetDoc` what shows the sheet: the canvases (a document with sheets), else the pictures or the WebView as before. Only that one is mounted; `sheetDoc` is refetched per `revision` while the canvases show it. A later document with no sheets hands the preview to the pictures or the WebView, once and for good. |
| `nsh/screens/print/native.ts` | `PrintActions.sheetDoc?` + type re-exports; `REAL_ACTIONS` wires it. |
| `nsh/theme/sheet-fonts.ts` + `nsh/theme/fonts/{arimo,tinos}-*.woff2` | The frozen sheets' fonts (Arimo variable, Tinos 400/700), copied from `html-frozen/fonts/`. Imported in `App.tsx`. |
| `nsh/shots/nshhtml.test.tsx` | Real-window shot test, light + dark. |

## What the parser understands

Only what the pipeline writes — it is not a general HTML parser:

- `.sheet` per printed page (`data-preview-label`, `flow` flag, paper size),
  `.page` form boxes with the page's fit folded into an affine `[a..f]`.
- `.rl` SVG rule layer, in document order: `<rect fill>` and `<image href>`
  (base64 PNG data URLs) with `matrix(...)` transforms.
- `.t` caption runs and `.fi.fs` field values: position, box, font family /
  size / weight / italic / color, text-align, exact baseline positioning,
  transform-origin, and `letter-spacing` (matched via canvas measureText scaling).
- `<style>` blocks: `#id` transform overrides, the `.sheet>.page` fit in both
  forms the paper CSS writes (`transform` with margins; `zoom` with auto
  margins on Windows and Android), `.fhN` font classes, `.fi.fs`/`.fc` flex
  alignment, comb `.s` slots, `data-overflow-of` cell insets.
- Words in a sheet that are in no caption and no field are not laid out, and
  neither is a caption or a field value with no place on a page (a value
  outside any cell or slot, a caption outside every page). The parser reports
  the first of such words (`SheetDoc::unread`), so nothing is left out
  without a word: see the first known gap.

## Known gaps vs a browser

- Running HTML is not drawn: a confirmed return's receipt page (BIR's email), a
  plain continuation table, the "Test send: not filed" strip. A document with
  such words (`unread`) or with a flow sheet (`.sheet-flow`, whose height only
  an HTML layout gives) is not drawn on canvases at all: `sheet_document_for`
  sends it with no sheets, and the window shows it on the HTML path, whole.
  The Form guide comes with the canvases, so such a preview has none.
- `word-spacing` is not applied.
- `font-kerning:none` is not applied: the kit's canvas always kerns, so a caption
  run can end about a pixel short of the web view's (on 2551Q, a hair of space
  before the period after "Taxpayer"). `docs/proof/716/macos/compare/` shows it.
- On Windows the kit's canvas (0.8.1) lays text out with the system's font
  collection only, so the faces the app registers (Arimo, Tinos) are not found
  there and the text falls to Segoe UI. `SheetCanvas.tsx` (`canvasFamily`)
  names Arial and Times New Roman on Windows, the installed faces Arimo and
  Tinos are metric-compatible with: places and widths hold, the letter shapes
  are Arial's. Drop the mapping when the kit's canvas reads registered fonts.
- `transform-origin` percentages on `.t` runs fall back to 0 (runs have no
  measurable width at parse time; all frozen forms use absolute point origins).
- Anything the frozen CSS draws that is not a rect/image/text run (gradients,
  borders via `border-*`, pseudo-elements) is not reproduced — none appear in
  the current 43 forms' sheets.

## Migrating another form

The parser is generic: **no per-form code is needed** for a form whose sheet
HTML the pipeline already emits. What a port adds is the form's code to the
canvas gate (`CANVAS_FORMS` in `nsh/src/print.rs`, 2551Q only today; the
window follows the document it is sent, so there is no second list in TSX):
until then that form's preview stays on the HTML path. For each new
form (or after the frozen HTML changes):

1. `cargo test -p nsh-app-ebirforms sheetdoc` — the parser tests include a real
   sheet; add a dump of the new form's static HTML as a fixture if its markup
   exercises new CSS (see `dump_static_sheet` in `sheetdoc.rs`, an ignored
   test run by name with `-- --ignored`, for how the 1604C fixture was made:
   fill a return, print-preview it, save the HTML).
2. `just nsh-test` — headless suites, incl. `PreviewWindow.test.tsx`.
3. `just nsh-shots nshhtml` then `just nsh-shots print` — real windows, PNGs in
   `~/BuwizNsh/evidence/`. Compare the canvas sheet against the WebView path
   (`PreviewDemo` `mode: "webview"` omits `sheetDoc`) for drift.
4. Real app: open a filled return of that form -> Print preview -> eyeball the
   sheet, zoom 100%, Save as PDF (PDF still comes from the web engine, so it is
   the reference to diff against).

## Verifying a migration visually

- Side-by-side: run the preview twice — once with `sheetDoc` (canvas), once
  with the demo's `webview` mode — and diff the PNGs. Expected: identical
  layout; sub-point text drift only where `letter-spacing`/`scaleX` applied.
- ASCII check: downsample a screenshot to ~80x60 luminance chars; table grids,
  caption blocks and the signature box should be plainly visible.

## Effort estimate (from the 2551Q spike)

- Parser + bridge + canvas + window wiring + fonts + tests: done, ~1 session.
- Per additional form: mostly verification (steps 1-4 above). Forms whose
  sheets use only the supported subset need no code; a form needing a new CSS
  feature (e.g. gradients) is a parser + canvas extension, estimated hours not
  days.
- Remaining risk: pixel-diff the whole 43-form corpus once against the WebView
  output to catch any sheet using an unsupported construct.
