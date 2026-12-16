# P5 HTML Print Consumer Inventory (`html-removal/union`)

Base commit: `009b3acae0f8f381436f13bdfe11a3a00a926f80` (`html-removal/union`)
Finalized on: `html-removal/p5-final` (from `html-removal/union-next` `827bb99f`)

Status legend:
- **done (deleted)** — removed from all 5 shipped platforms (macOS, iOS, Linux, Android, Windows).
- **done (native)** — replaced by native `bir-sheet` PDF / `PageOps` / platform print handoff on all 5 platforms.
- **oracle-only (retained)** — retained strictly for the `print-oracle` dev feature (#1281), `html-frozen/` reference inputs, oracle/contract tests, and legacy certification tooling.
- **linux-no-webkit (tracked separately)** — Linux WebKitGTK feature exclusion & `scripts/setup-linux-nsh.sh` cleanup handled on `html-removal/linux-no-webkit`.

## 1. `bir-print` modules (`crates/bir-print/src/`)

| Item | Location | Native replacement (all 5 platforms) | Status |
| --- | --- | --- | --- |
| `frozen_html` (`filled_document*`, `ReceiptPage`, `cell_writer_map`, `printed_writer_keys`, `unprinted_keys`, `printed_cells`, `printed_text`, `stacked_lines`) | `crates/bir-print/src/frozen_html.rs` | `bir_sheet::filled_for` + `bir_sheet::layout` + `bir_sheet::pdf::write_pdf` | **oracle-only (retained)** |
| `print_html` (`PAPER_WIDTH_PT`, `PAPER_HEIGHT_PT`, `prepare_html`, `inject_override`, `inject_print_css`, `staticize`, `field_map`, `cell_text`) | `crates/bir-print/src/print_html.rs` | `bir_sheet::{PAPER_WIDTH_PT, PAPER_HEIGHT_PT}` + native PDF | **oracle-only (retained)** |
| `html_output` — retired WebView preflight state machine | `crates/bir-print/src/html_output.rs` | Unused on all 5 platforms | **done (deleted)** |
| `html_output` — shared PDF validation & evidence stamping (`finalize_native_pdf`, `validate_pdf_*`, `apply_pdf_evidence`) | `crates/bir-print/src/html_output.rs`, `pdf_output.rs` | Shared native + oracle PDF validator | **done (native)** |
| `html_output` — WebKit PDF normalization (`normalize_wkpdf_page_from_css_pixels`, `merge_single_page_pdfs`) & file export helpers | `crates/bir-print/src/html_output.rs` | `mac::make_pdf` (`print-oracle`) and certification tool tests only | **oracle-only (retained)** |
| `continuation` & `band_continuation` | `crates/bir-print/src/{continuation,band_continuation}.rs` | `bir_sheet::{continuation,band_continuation}` | **oracle-only (retained)** |

## 2. `nsh/src/print.rs`, `nsh/src/lib.rs`, & `crates/bir-app-api` Legacy HTML Entries

| Item | Location | Native replacement (all 5 platforms) | Status |
| --- | --- | --- | --- |
| `uses_legacy_html_preview`, `legacy_html_for`, `legacy_html_for_key`, `legacy_doc_for`, `legacy_update_script`, `platform_pdf` | `nsh/src/print.rs` | All 5 platforms use `bir-sheet` `PageOps` + `native_pdf_for` | **done (deleted)** |
| `form_print_html` alias & `open_in_system_browser` fallback | `crates/bir-app-api/src/bir_module.rs`, `client_scope.rs`, `nsh/bir/{types.d.ts,functions.ts}` | `screen_form_print` -> `open_print_preview` (structured `PrintState`) | **done (deleted)** |
| `mac::make_pdf` & WKWebView capture helpers (`CSS_PER_PT`, `for_capture`, `assemble_pdf`) | `nsh/src/print.rs` | Gated on `#[cfg(any(test, feature = "print-oracle"))]` | **oracle-only (retained)** |
| `mod sheetdoc` | `nsh/src/lib.rs`, `nsh/src/sheetdoc.rs` | Gated off shipped builds (`test` / `print-oracle` only) | **oracle-only (retained)** |
| Duplicate `bir-sheet` macOS dep & stale WKWebView comment | `nsh/Cargo.toml` | Single unconditional `bir-sheet` dep | **done (deleted)** |

## 3. Platform Print Adapters

| Item | Location | Native replacement | Status |
| --- | --- | --- | --- |
| macOS print | `nsh/src/print.rs` (`mod mac`) | Native `bir-sheet` PDF -> PDFKit `NSPrintOperation` | **done (native)** |
| iOS print | `nsh/src/print.rs` (`mod ios_print`) | Native `bir-sheet` PDF -> `UIPrintInteractionController` | **done (native)** |
| Linux print | `nsh/src/print.rs` (`mod linux_print`) | Native `bir-sheet` PDF -> GTK 4 `GtkPrintUnixDialog` + `bir_sheet::raster` fallback | **done (native)** |
| Android print | `nsh/src/print_android.rs` | Native `bir-sheet` PDF -> `NativePdfPrintDocumentAdapter` | **done (native)** |
| Windows print (`engine_print`, WebView2 HTML print) | `nsh/src/print/windows.rs`, `nsh/src/print.rs` | Native `bir-sheet` PDF + Win32 GDI/XPS banded printing | **done (native)** |

## 4. Blitz / vello CPU Preview (`nsh/src/sheets.rs`)

| Item | Location | Native replacement | Status |
| --- | --- | --- | --- |
| `nsh/src/sheets.rs` + Blitz/vello deps | `nsh/src/lib.rs`, `nsh/Cargo.toml` | Native `SheetCanvas` (`PageOps`) on all desktop + Android platforms | **done (deleted)** |

## 5. `print-overrides`, `html-frozen` Readers, CI Workflows, and Packaging

| Item | Location | Native replacement | Status |
| --- | --- | --- | --- |
| Android embedded `print-overrides/*.css` table | `crates/bir-app-api/build.rs`, `print_sheet.rs` | Native `bir-sheet` PDF / `PageOps` | **done (deleted)** |
| macOS / iOS / Linux / Windows `print-overrides` packaging & smoke checks | `justfile`, `packaging/linux/*`, `scripts/package_*` | Native `bir-sheet` PDF / `PageOps` | **done (deleted)** |
| `print_sheet.rs` (`prepare_html_for`), `html-frozen/` readers, `hexuria/buwiz-forms-html` workflow checks | `crates/bir-app-api/src/print_sheet.rs`, `crates/bir-print/src/frozen_html.rs`, `.github/workflows/*` | Oracle reference inputs & release-gate policy tests | **oracle-only (retained)** |
| Unused `libwebkit2gtk-4.1-dev` apt installs in CI | `.github/workflows/{ci,release,release-macos,bir}.yml` | Retired GPUI/WebKitGTK 4.1 print lane | **done (deleted)** |
| `libwebkit2gtk-4.1-dev` in legacy HTML certification lane | `.github/workflows/html-candidate-certification.yml`, `scripts/setup-linux.sh`, `scripts/linux_candidate_certification.py` | Legacy HTML candidate certification lane | **oracle-only (retained)** |
| Linux WebKitGTK 6.0 (`nsh.json` feature exclusion, CI apt, Linux packages, `scripts/setup-linux-nsh.sh`) | `nsh/nsh.json`, `.github/workflows/*`, `packaging/linux/*`, `scripts/setup-linux-nsh.sh` | Native GTK 4 without WebKitGTK | **linux-no-webkit (tracked separately)** |
