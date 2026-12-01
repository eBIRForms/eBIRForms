---
name: nsh-form-port
description: Port one BIR form's print preview from the current HTML rendering to the shared native NSH Canvas sheet renderer, with reactive updates, dynamic-row validation, form-guide bounding boxes, and before/after proof.
---

# Port one BIR form to a native NSH print sheet

Use this skill only after draft PRs #718 (native Canvas sheets) and #784 (print-preview form guide) have been reviewed, fixed, merged and landed as the shared base. The owner starts groups only after open PRs are clear and gives the go. Work on the current fleet machines.

Never use or download official BIR PDFs for this work. The reference is today's HTML print preview in the app, because it already contains corrections the old PDFs lack.

## Reference files

Study these before editing:

- `docs/nsh-forms/STUDY.md` — architecture, rules, risks and decisions.
- `docs/nsh-forms/INVENTORY.md` — form metrics and complexity.
- `docs/nsh-forms/GROUPS.md` — the assigned group and its ready-to-file issue.
- `nsh/src/sheetdoc.rs` — static sheet parser (in #718, not on main).
- `nsh/src/print.rs` — `SheetDocument` wire types and `Print.sheet_doc(key)`.
- `nsh/screens/print/SheetCanvas.tsx` — Canvas painter and hit testing (in #718, not on main).
- `nsh/screens/print/PreviewWindow.tsx` — revision-tracked preview and toolbar.
- `nsh/screens/print/focusBridge.ts` — form-guide contract (in #784, not on main).
- `nsh/theme/sheet-fonts.ts` — Arimo/Tinos registration (in #718, not on main).
- `crates/bir-app-api/src/print_sheet.rs` and `crates/bir-app-api/src/static_html.rs` — static HTML preparation.
- `crates/bir-print/src/frozen_html.rs` — frozen sheet generation, writer maps and print semantics.
- `html-frozen/<print-slug>/index.html`, `form.css`, `writer-cells.json` — the form's actual reference layout.

The 2551Q implementation in draft PR #718 is the model. Its proof material lives under `docs/proof/nsh-html-2551q/` on that branch.

## Non-negotiable rules

1. Reuse the same static sheet HTML the current HTML preview generates. Do not redesign layout from PDFs, screenshots or measurements outside the app.
2. Do not create a per-form canvas renderer. Extend the generic parser/canvas only for generic missing constructs.
3. Keep sheet geometry in points end to end; `SHEET_PT = 4 / 3` only at Canvas scale.
4. Preserve frozen paint order: white paper, rules/images, captions, then field values.
5. Use the frozen sheet fonts and exact sizes: Arimo/Tinos, exact baselines, font weights/styles/colors, transforms and letter spacing.
6. Comb `.s` slots are character geometry inside one writer field, not independent form fields. Preserve negative-sign placement.
7. Preserve checkbox/radio marks, images, rules, shading and continuation bands exactly as the current HTML render does.
8. Dynamic rows remain owned and validated by the form engine. The preview must render the rows produced by the existing print map; never relax validation to make proof easier.
9. Overflow, truncation, continuation and `data-overflow-of` semantics belong to the print engine. Do not retruncate or invent fallback text in Canvas.
10. Form-specific fixes go in the form/print-map layer, not in `SheetCanvas`.
11. The preview path must be native Canvas. Do not reintroduce a WebView fallback for the form being ported.
12. The paper remains white in both app themes.
13. Do not delete the old HTML/WebView path in a form port. Deletion is one later cleanup PR after all forms pass.

## Step-by-step recipe

1. Confirm the shared base is merged and identify the exact form, version and print slug in `html-frozen/keys/<form-id>.json`.
2. Read the form's agent JSON rows and bindings, `html-frozen/<slug>/index.html`, `form.css` and `writer-cells.json`. Inventory comb fields, dynamic paths, continuation cells, images and special overlays.
3. Generate/fill the current sheet through the existing print path. Parse it with `sheetdoc` and add or update focused parser assertions for page count, rules, captions, fields, cells, fonts, images, comb slots and dynamic rows.
4. Run the parser on a filled worst-case form. If parsing fails or drops a generic construct, fix `sheetdoc.rs` (in #718, not on main) generically and add a regression fixture.
5. Verify writer-key coverage. Every visible input cell needed by the form guide must resolve to a writer key or have an explicit reason it cannot. Fix writer-cell metadata or form bridge mapping, not hit-testing heuristics.
6. Verify reactive behavior: open form and preview side by side, edit representative fields, and confirm the preview repaints on revision change without reopening.
7. Exercise every dynamic path at minimum, middle and maximum supported rows. Include add/edit/delete and validation-failure cases. Confirm printed expansion and Canvas output match the current HTML behavior.
8. Exercise the form guide on desktop. Prove union, multi and single modes as applicable; hover bounding boxes and click-to-focus must target the right row/control, including schedule rows.
9. Capture BEFORE/AFTER proof per page. BEFORE is today's HTML print preview; AFTER is the native Canvas preview. Put them side by side and add a pixel diff or overlay where the tooling allows. State machine, platform, exact command and tolerance.
10. Prove PDF/physical print behavior is unchanged if those paths still use the platform web engine. Do not delete those paths.
11. Run the acceptance gates with the safety environment set on every run: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`.

## Proof commands

Use the pinned Ubuntu 24.04 container or the platform needed for real-window shots:

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <form-or-group-shot-name>   # real-window-capable machine only
```

Add focused tests/shots for the assigned form and report their exact commands, counts and artifact paths. The repo's existing `nsh-shots` recipe is macOS-only; do not claim Linux real-window shots unless the tooling has been extended.

## Acceptance checklist

- [ ] Every page renders through NSH Canvas with no preview WebView.
- [ ] BEFORE/AFTER side-by-side proof exists for every page.
- [ ] Pixel diff or overlay included where tooling allows; tolerance documented.
- [ ] Fonts and sizes match the 2551Q model.
- [ ] Comb fields and negative values match.
- [ ] Checkboxes/radios, rules, images and shaded areas match.
- [ ] Reactive edits appear in the open preview.
- [ ] Dynamic rows keep validation and print expansion.
- [ ] Continuation/overflow behavior matches exactly.
- [ ] #784 hover bounding boxes and click-to-focus work for all mapped targets.
- [ ] Writer-key gaps are either fixed or explicitly justified.
- [ ] PDF/print output path is unchanged.
- [ ] Required gates pass and counts are reported.
- [ ] No official BIR PDF was used.
- [ ] No old preview path was deleted.

## Common pitfalls

- Comparing to an official PDF instead of today's HTML preview.
- Treating comb slots as independent data fields.
- Letting app theme colors or Inter leak into the sheet.
- Using browser pixel units instead of sheet points before final Canvas scaling.
- Painting field values under captions or rules instead of over them.
- Fixing a missing generic CSS feature with a per-form canvas hack.
- Testing only empty forms; worst-case filled values are where width, overflow and comb defects appear.
- Testing only the first page of multi-page sheets.
- Forgetting rows added beyond the initially visible schedule capacity.
- Hover-testing only simple single fields and missing union/multi groups.
- Claiming visual proof from headless tests. Headless tests prove behavior, not pixels.
