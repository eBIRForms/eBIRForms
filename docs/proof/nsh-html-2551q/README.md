# NSH HTML spike proof: 2551Q print preview on canvas

The print preview's filled sheet is drawn by NSH `<Canvas>` instead of a web
view: `nsh/src/sheetdoc.rs` parses the same static sheet HTML the WebView path
loads, `Print.sheet_doc(key)` ships it to the window as drawing ops, and
`SheetCanvas.tsx` paints rules, captions and field values. The PDF and the
printed page still go through the platform web engine on that same HTML.

- App: `just nsh-run` debug build, macOS, light theme.
- Return: BIR Form 2551Q (Quarterly Percentage Tax Return), Q3 2026, demo
  taxpayer Dela Cruz Jane, TIN 123-456-789 — a copy of the owner's data DB,
  test environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1
  BIR_SFTP_DRY_RUN=1`).
- Path: Home -> Drafts -> 2551Q Q3 2026 (Dela Cruz Jane) -> Print preview.

## Files

- `preview-2551Q-q3-2026.png` — the preview window at "Fit width": both form
  pages of the Folio sheet rendered as canvases ("A4 · 2 pages · Folio sheet
  at 88%"). Table grids, caption blocks and the payment/signature boxes are
  all present; no web view is in the window.
- `preview-2551q-q3-2026.mp4` — ~12 s screen recording of the same window,
  including a switch to 100% zoom: the sheet scales and stays sharp, proving
  the canvas repaints natively.

## Reproduce

See `docs/nsh-html-forms.md` for the pipeline and the per-form checklist.
Short version: `just nsh-check && just nsh-build && just nsh-test`, then
`just nsh-shots nshhtml` (real-window PNGs in `~/BuwizNsh/evidence/nshhtml/`),
or run the app and open any filled return's Print preview.

Known unrelated failure: `just nsh-shots print` fails at
`preview 2551Q: revision [2-9]` on this base with or without the canvas path
(verified by disabling `sheetDoc` in `REAL_ACTIONS`); the form's gated-item
changes since the test last ran (Nov 15) look like the cause — pre-existing,
not from this spike.
