# Shared base that must land before the nine groups

Owner decision **D1**: draft PRs #718 and #784 are reviewed, fixed and merged first. The nine groups do not start until open PRs are cleared, this base has landed, and the owner says go.

## Extraction plan

One shared-base owner/maintainer should prepare the landing PRs. Do not let each group extract or reconcile this code independently.

1. Land current main into #718. Expect the largest conflicts in `crates/bir-print/src/frozen_html.rs`, plus overlaps in `nsh/src/print.rs`, `nsh/screens/print/PreviewWindow.tsx` and `PreviewWindow.test.tsx`.
2. Separate generic native-sheet machinery from 2551Q-specific form completion. Generic machinery stays in the shared base; 2551Q data/validation/print-map fixes remain reviewable as form-specific changes.
3. Extract or keep as common modules:
   - `nsh/src/sheetdoc.rs` (in #718, not on main) — form-agnostic static sheet parser;
   - `nsh/src/print.rs` — `SheetDocument` wire types and `Print.sheet_doc(key)`;
   - `nsh/screens/print/SheetCanvas.tsx` (in #718, not on main) — drawing, scaling and hit testing;
   - `nsh/theme/sheet-fonts.ts` (in #718, not on main) plus Arimo/Tinos assets — native sheet font registration;
   - writer-cell extraction/writer map plumbing in `crates/bir-print` and `crates/bir-app-api`.
4. Remove the hard-coded 2551Q dynamic writer-key special case or make it data-driven before other forms depend on it.
5. Merge #784 on top, keeping `focusBridge.ts` (in #784, not on main), hit-box hover/click behavior, toolbar/zoom and form-page focus registration generic.
6. Add base tests: parser fixtures beyond 2551Q, revision reactivity, union/multi/single guide targets, dynamic-row targets, no-writer/no-form behavior, font/paint-order proof and real-window 2551Q shots on a real-window-capable fleet machine.
7. Required base gates: `cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc`, `just nsh-check`, `just nsh-build`, `just nsh-test`, plus owner-requested workspace gates.

## Collision rule

After this base lands, group PRs may add form-specific proof, writer mappings and parser coverage for generic constructs. They must not fork `SheetCanvas`, create per-form canvas renderers, or delete the old preview path. The old HTML/WebView preview is removed once, by owner decision D3, after every group passes.
