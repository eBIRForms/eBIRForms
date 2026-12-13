# Native NSH print sheets — study

Scope: study and porting plan only. No forms were built and no app code was changed. The reference for every port is **today's HTML print preview in the app**, not official BIR PDFs: the HTML already carries corrections the old PDFs lack (the owner's example is TIN `[3]-[3]-[3]-[5]` versus older `[3]-[3]-[3]-[3]`). The conversion is therefore a faithful HTML-preview-to-native-Canvas conversion, not a fresh interpretation of the BIR documents.

## 1. How draft PR #718 works end to end for 2551Q

> **As landed.** Pull request #1160 carries #718's parser and canvas and #784's form guide, for 2551Q only. The draft's other 2551Q changes described in sections 1 and 2 did not land, and today's app stands for each: Schedule 1 has six rows on the form page and in the print, with main's refusal to queue or send more, main's ATC list and main's rate text (more rows is issue #1166); a negative amount prints by the print layer's own rule, with no separate minus sign; a pair of radios keeps one answer (issue #1163). Where a sentence below says otherwise, it describes the draft.

### Pipeline

#718 does not redesign the sheet data. It reuses the exact static HTML the current preview already generates:

```text
bir-app-api print_sheet::prepare_html_for + static_html::staticize
  -> the same per-form static HTML string the WebView path loads
  -> nsh/src/sheetdoc.rs (in #718, not on main) :: parse_with_writers
  -> SheetDoc { sheets: Vec<SheetPaper> }, in points end to end
  -> nsh/src/print.rs SheetDocument / SheetPaper / SheetFormPage / SheetRule / SheetText / SheetCell
  -> Print.sheet_doc(key) across the NSH native bridge
  -> nsh/screens/print/PreviewWindow.tsx, revision-tracked
  -> nsh/screens/print/SheetCanvas.tsx (in #718, not on main)
  -> NSH <Canvas> fillRect / drawImage / fillText
```

The important boundary is that HTML remains an input serialization, not a rendering engine. No WebView participates in preview layout or painting. PDF generation and physical printing are explicitly not moved by #718: they still use the platform web engine against the same static HTML so their output remains unchanged.

### Geometry and painting order

The parser understands the frozen sheet structure: `.sheet`, `.page`, the SVG `.rl` rule layer, `<rect fill>`, `<image href>` data URLs, caption runs `.t`, field-value runs `.fi.fs`, inline and stylesheet CSS, transforms and transform origins, font family/size/weight/italic/color, exact baselines, letter spacing, comb `.s` slots, and `data-overflow-of` insets.

Everything is represented in sheet points (1/72 inch). `SheetCanvas.tsx` (in #718, not on main) converts those points to canvas display units with `SHEET_PT = 4 / 3` (canvas units are 1/96 inch). At 100% zoom the canvas scale is exactly `4/3`; Fit width and zoom rescale the same drawing rather than rasterizing a fixed bitmap.

Paint order matches the frozen HTML: white paper, rule layer/images, captions, then field values. That ordering matters because field values can cover guide lines or captions exactly as the current sheet does.

### Fonts and sizes

2551Q is the font model. `nsh/theme/sheet-fonts.ts` (in #718, not on main) registers the frozen sheet fonts as native assets: Arimo variable normal/italic and Tinos regular/bold, the same Open Font License files carried by `html-frozen/fonts/`. The canvas uses the sheet CSS family names (`Arimo`, `Tinos`) and the parsed point sizes. Text drawing uses the parser's resolved baseline and horizontal scale for letter spacing. This is why 2551Q is the reference implementation for typography: the sheet does not use the app UI's Inter font or theme type scale.

### Comb slots, checkboxes, rules and images

A comb cell is one `.c` cell containing individual `.s` slot boxes. The parser preserves both the whole field run and the slot geometry, so one writer value can be distributed across character boxes without treating each slot as a separate form field. Negative comb placement is part of the print data: the minus sign can be its own positioned field rather than a text prefix.

Checkbox/radio marks, lines and shaded regions come through the same rule/text/image model as every other mark. SVG rule-layer rectangles become canvas fills; embedded base64 PNG images become canvas images. The parser does not need a browser CSS engine for these because the frozen HTML is already absolutely positioned.

### Reactive refresh

`PreviewWindow.tsx` tracks the same form revision as the existing `sheets()` path. Any form-page edit that advances the form revision causes `Print.sheet_doc(key)` to be refetched; the accessor passed into each `SheetCanvas` re-reads and the canvas repaints. There is no separate “refresh preview” step and no cached HTML document owned by the window.

### Dynamic rows

2551Q Schedule 1 is the proof case. The form engine owns row validation and data; print mapping expands those rows into writer keys before static HTML generation. #718 also carried 2551Q-specific completion work: rows 7–22 were wired through values, print map, fill and delete; the six-row validation error was removed; ATC selection and zero-percent rate formatting were corrected. The canvas parser then sees the expanded rows as ordinary absolutely positioned cells. Porting another form must not bypass its existing dynamic-row validation: rows are still produced and validated by the form engine and printed through the established print map.

## 2. Rules and fixes from #718 every form must follow

1. **Use the same static sheet input as the HTML preview.** Never rebuild layout by hand from the official PDF or a screenshot.
2. **No per-form canvas renderer.** Extend the shared parser for missing generic constructs; do not fork a 1701 canvas, a 2550Q canvas, and so on.
3. **Points end to end.** Do not introduce pixel measurements before the final canvas scale.
4. **Frozen paint order:** paper, rules/images, captions, fields.
5. **Frozen fonts and exact sizes:** Arimo/Tinos, sheet point sizes, exact baselines, letter-spacing compensation.
6. **Comb integrity:** writer values map to whole cells; `.s` slots are geometry for character distribution and hit testing, not independent data fields.
7. **Negative money/comb placement must stay positioned as in the sheet**, including separate minus signs.
8. **Rule 6 continuation/specify behavior is data plus geometry.** Continuation bands inherit the origin cell identity for hover/highlighting and must not become unrelated text boxes.
9. **Dynamic rows remain form-engine data.** Canvas never invents rows and never relaxes validation.
10. **Overflow and truncation semantics are print-engine semantics.** Canvas must display the already-resolved value; it must not silently retruncate or expand it.
11. **No WebView fallback in the native preview.** PDF/printing may remain on the platform web engine until the separate cleanup decision, but the preview proof must be the Canvas path.
12. **Theme does not recolor paper.** The sheet paper stays white and print colors remain print colors in light and dark app themes.
13. **Form-specific fixes belong in the form/print-map layer, not in the canvas.** For example 2551Q's ATC labels, rate formatting, maximum lengths and Schedule 1 row expansion are not generic canvas concerns.

## 3. What #784 adds and how every form gets it

#784 layers the interactive form guide on top of #718. It is desktop-only and off by default. The preview toolbar becomes icon buttons with zoom (`Fit width`, 10–400%, keyboard shortcuts), a popover summary, print/save actions, and a **Form guide** switch shown only for the native desktop path.

The parser/bridge now carries `SheetCell` hit boxes: cell id, writer key and rectangle in form-page points. `SheetCanvas` converts pointer coordinates back through sheet scale and the page affine transform. `hitCell` picks the smallest overlapping cell with a writer key. `focusBridge.ts` (in #784, not on main) is the contract between preview and form page:

- `union`: one box around a grouped target, such as a schedule row or peso+cent money join;
- `multi`: simultaneous boxes around related cells, such as TIN `[3]-[3]-[3]-[5]`, multi-line address, Rule 6 specify+band, or Year Ended MM/YYYY;
- `single`: one box around one split option or isolated field.

Hover resolves `(cell id, writer key)` through the active form bridge and draws the rectangles. Clicking focuses the main window, scrolls the form page to the target row, highlights it and focuses the requested control.

Every form gets the feature only when its writer-cell mapping is complete. That means `writer-cells.json`/the print writer map must connect printed cells to real writer keys, and the form page bridge must know how to resolve those keys to rows and focus targets. Dynamic rows also need stable row-index mapping. This is part of each group acceptance proof, not an optional polish item.

## 4. Code and boilerplate removable after every form is ported

Owner decision **D3**: deletion happens in **one clean-up PR after all nine groups pass**, not form by form. Approximate current line counts on main:

| Path | Rough size | Disposition after all proofs |
|---|---:|---|
| `nsh/screens/print/PreviewWindow.tsx` | 186 lines now; larger after #718/#784 | Remove the WebView/image fallback render branches, keep toolbar, zoom, native sheet canvas and form guide. |
| `nsh/screens/print/host.tsx` | 100 lines | Remove preview WebView host wiring if present after the base lands; keep window lifecycle. |
| `nsh/screens/print/native.ts` | 44 lines | Remove obsolete print-preview bridge entry points only if the shared base supersedes them. |
| `nsh/screens/print/store.ts` | 69 lines | Remove state used only by the HTML/image fallback. |
| `nsh/src/print.rs` | 4,447 lines | Remove the preview HTML/image wire path and legacy preview-only endpoints; retain PDF/printing orchestration and `sheet_doc` native types. |
| `crates/bir-app-api/src/print_sheet.rs` | 475 lines | Keep static-sheet preparation while PDF/printing consumes it; remove only preview-only HTML serving branches after replacement. |
| `crates/bir-app-api/src/static_html.rs` | 11 lines | Likely remains because static HTML is still the common sheet serialization unless PDF/printing is also rebuilt. |
| `crates/bir-print/src/html_output.rs` | 1,692 lines | Do **not** assume deletion: PDF/printing may still depend on it. Decide in the cleanup PR after tracing real callers. |
| `crates/bir-print/src/print_html.rs` | 423 lines | Same: delete only if no PDF/printing caller remains. |
| `crates/bir-print/src/frozen_html.rs` | 19,318 lines | Mostly remains as the sheet generator/staticizer. Remove only preview-only branches and dead helpers after caller analysis. |
| `crates/bir-print/src/continuation.rs` and `band_continuation.rs` | 5,196 + 2,193 lines | Remain while continuation semantics are shared by print/PDF; not automatically removable. |

The safe expectation is deletion of hundreds of lines of preview fallback/window plumbing, not deletion of `bir-print` wholesale. The exact cleanup PR must trace callers rather than use these counts as a deletion list.

## 5. Shared base: getting #718 and #784 merge-ready first

Owner decision **D1** makes this the first implementation task. No group starts before both are merged.

### Extract into common modules

From #718:

- `nsh/src/sheetdoc.rs` (in #718, not on main): parser and geometry model, kept form-agnostic. Move any remaining 2551Q writer-key special case behind a data-driven writer map.
- `nsh/src/print.rs`: `SheetDocument` wire types and `Print.sheet_doc(key)` bridge.
- `nsh/screens/print/SheetCanvas.tsx` (in #718, not on main): generic drawing, scaling and hit testing.
- `nsh/theme/sheet-fonts.ts` (in #718, not on main) and font assets: one registration point.
- writer-cell extraction and cell writer map plumbing in `crates/bir-print`/`bir-app-api`.

From #784:

- `nsh/screens/print/focusBridge.ts` (in #784, not on main): preview/form bridge contract.
- Preview hit-box types and hover/click drawing in `SheetCanvas.tsx` (in #718, not on main).
- Form-page bridge registration/resolution/focus implementation.
- Toolbar/icon/popover/zoom keyboard behavior in `PreviewWindow.tsx`.

### Tests the base still needs

- Parser fixtures beyond 2551Q: at least one small one-page sheet, one comb-heavy withholding sheet, one multi-page income sheet, one image-heavy sheet and one continuation/overflow sheet.
- Golden structural tests for pages/rules/text/fields/cells, not only smoke counts.
- Reactive test: edit field -> revision changes -> `sheet_doc` output changes.
- Form-guide headless tests for union, multi, single, dynamic-row targets and no-open-form/no-writer-key cases.
- Canvas draw smoke/shot test proving paint order, font registration, comb slots, images, transform/letter spacing and white paper in dark theme.
- Real-window proof for 2551Q on a supported fleet machine, because the repo's `nsh-shots` recipe is `[macos]` and does not run on this Linux VM.
- Merge-ref gates on the exact base: `cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc`, `just nsh-check`, `just nsh-build`, `just nsh-test`, plus the repo's Rust workspace gates requested by the owner.

### Expected conflicts with current main

A mechanical merge-tree inspection shows the heavy overlap is real, not theoretical:

- `crates/bir-print/src/frozen_html.rs`: main has continued print/font/guard work while #718 carries 2551Q print-map and Rule 6 fixes. This is the largest conflict risk.
- `nsh/src/print.rs`: main now has recent print-job sweep/path work; #718 adds sheet-document bridge code in the same area.
- `nsh/screens/print/PreviewWindow.tsx` and `PreviewWindow.test.tsx`: toolbar/render-path changes overlap with current preview behavior.
- `nsh/screens/print/*` generally: #784 must be rebased/merged after #718 rather than treated as independent.
- Kit/field files may conflict indirectly through the open kit-pin and form-control work, even when they are not print files.

The base owner should first land a mechanical merge of current main into #718, separating generic parser/canvas changes from 2551Q form-completion fixes. Then #784 should be merged on top. That work belongs to the shared-base owner/maintainer, not to the nine form groups; the groups must not each resolve these conflicts differently.

## 6. Risks and unknowns

- **Parser coverage:** `word-spacing`, percentage transform origins in some positions, gradients, border drawing and pseudo-elements are known unsupported or partially supported. #718 reports that current sheets do not need several of these, but the claim must be verified across all 43 forms.
- **Font fidelity across platforms:** Canvas text shaping and font fallback can differ by platform even with embedded fonts. Exact visual proof must identify platform-specific antialiasing separately from layout errors.
- **Hit-box completeness:** writer keys may be missing or ambiguous for generated, joined, continuation or dynamic cells. The form guide will expose these gaps.
- **Dynamic-row edge cases:** maximum row counts, deletion in the middle, validation errors and print expansion are form-specific even though painting is generic.
- **Continuation bands:** Rule 6/specify bands carry origin identity and overflow semantics; incorrect grouping will show up as wrong hover boxes or truncated text.
- **Large sheets:** forms such as 1701, 1702MX and 1702RT have many slots and dynamic paths. Parser performance and canvas repainting cost need measurement.
- **PDF/printing boundary:** #718 intentionally does not move those paths. The cleanup PR must not delete shared static HTML machinery still needed for PDF output.
- **Linux shots:** the current `nsh-shots` recipe is marked `[macos]` and invokes `--target macos`; it does not produce real-window screenshots on this Linux VM. A macOS or otherwise real-window-capable fleet machine is required for visual shot proof unless the tooling is extended.

## 7. Decisions for the owner

1. **Shared-base ownership.** Options: (a) the print maintainer lands #718/#784; (b) the study lead prepares them; (c) one group owner does it. **Recommendation:** (a) or a single explicitly assigned shared-base owner. Never distribute this to the nine groups.
2. **Per-platform proof bar.** Options: (a) macOS visual proof plus Linux/headless gates; (b) macOS, Windows and Linux desktop proof; (c) every supported platform including iOS/Android for every form. **Recommendation:** start with (a) for each group, add one Windows smoke per group when available, and require mobile smoke only before the final cleanup because the Canvas path is shared.
3. **Pixel comparison tolerance.** Options: (a) exact pixels; (b) exact geometry plus tiny antialiasing tolerance; (c) visual review only. **Recommendation:** (b): exact structural geometry/text/font assertions plus pixel diff/overlay with a documented small tolerance where tooling allows.
4. **Unsupported CSS constructs.** Options: (a) extend the generic parser; (b) alter frozen HTML generation; (c) per-form canvas exceptions. **Recommendation:** (a) first, (b) only when the HTML is accidental rather than semantic, never (c).
5. **Dynamic-row proof depth.** Options: (a) representative rows only; (b) min/middle/max row counts; (c) exhaustive row counts. **Recommendation:** (b), with validation failure cases included.
6. **Group scheduling inside D5.** Options: (a) strict serial groups; (b) parallel groups after the base; (c) one pilot group then parallel. **Recommendation:** (c): run one pilot group immediately after the base, fold lessons into the skill, then parallelize the rest on fleet machines.
7. **Final cleanup timing.** Already decided by D3: one cleanup PR after every form passes. The remaining choice is whether PDF/printing stays on the web engine. **Recommendation:** keep PDF/printing unchanged in the first cleanup; delete only the preview WebView/fallback path, then evaluate PDF natively as a separate project.
