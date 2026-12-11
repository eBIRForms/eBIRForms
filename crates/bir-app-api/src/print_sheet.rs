//! A4 print layout for the frozen BIR sheets.
//!
//! The paper-fit and static-markup implementation lives in `bir-print` so the
//! app shell and the print proofs share exactly the same path. This module
//! adds the app-owned override stylesheet lookup.

pub use bir_print::print_html::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT, inject_override, prepare_html};

/// Per-form override layer: `print-overrides/<slug>.css`, read at render time
/// and injected after the frozen CSS for that slug only. The frozen HTML is
/// never edited.
///
/// Lookup order:
/// 1. `BIR_PRINT_OVERRIDES` — tests and overrides always win.
/// 2. The packaged layout beside the running executable
///    ([`crate::packaged`]): `Contents/Resources/print-overrides` in a macOS
///    bundle, `print-overrides/` beside the executable in a Windows/Linux
///    install or an unpacked archive, and `/usr/share/ebirforms/print-overrides`
///    for deb/rpm/pacman installs.
/// 3. Development checkout `<repo>/print-overrides` — debug builds only,
///    because a shipped binary must not resolve a path baked in at build time.
///
/// On Android there is no such folder: [`override_css`] reads the copy compiled
/// into the library ([`embedded`]) after `BIR_PRINT_OVERRIDES`.
pub fn overrides_dir() -> std::path::PathBuf {
    overrides_dir_from(
        bir_core::test_env::var_os("BIR_PRINT_OVERRIDES"),
        std::env::current_exe().ok(),
    )
}

fn overrides_dir_from(
    env_override: Option<std::ffi::OsString>,
    executable: Option<std::path::PathBuf>,
) -> std::path::PathBuf {
    if let Some(dir) = env_override {
        return std::path::PathBuf::from(dir);
    }
    if let Some(dir) = crate::packaged::dir(
        "print-overrides",
        executable.as_deref(),
        crate::packaged::directory_present,
    ) {
        return dir;
    }
    dev_overrides_dir()
}

/// The checkout's `print-overrides/` for development runs and tests.
#[cfg(debug_assertions)]
fn dev_overrides_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../print-overrides")
}

/// No packaged `print-overrides/` was found: the location it would have
/// occupied beside the executable (which simply reads as "no override").
#[cfg(not(debug_assertions))]
fn dev_overrides_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("print-overrides")))
        .unwrap_or_else(|| std::path::PathBuf::from("print-overrides"))
}

/// The per-form stylesheets compiled into the library: Android's only source,
/// since an Android app has no folder beside its executable (build.rs).
#[cfg(any(test, target_os = "android"))]
pub(crate) mod embedded {
    include!(concat!(env!("OUT_DIR"), "/print_overrides.rs"));

    /// `slug`'s stylesheet, if `print-overrides/` had one when the library was built.
    pub(crate) fn css(slug: &str) -> Option<&'static str> {
        SHEETS
            .binary_search_by(|(name, _)| (*name).cmp(slug))
            .ok()
            .map(|at| SHEETS[at].1)
    }
}

/// `slug`'s override stylesheet: `BIR_PRINT_OVERRIDES` first; then, on Android,
/// the compiled-in copy, and elsewhere the file in [`overrides_dir`].
fn override_css(slug: &str) -> Option<String> {
    let file = format!("{slug}.css");
    if let Some(dir) = bir_core::test_env::var_os("BIR_PRINT_OVERRIDES") {
        return std::fs::read_to_string(std::path::Path::new(&dir).join(file)).ok();
    }
    #[cfg(target_os = "android")]
    {
        embedded::css(slug).map(str::to_owned)
    }
    #[cfg(not(target_os = "android"))]
    {
        std::fs::read_to_string(overrides_dir().join(file)).ok()
    }
}

/// [`prepare_html`] plus `slug`'s override stylesheet (when `apply_override`
/// and there is one).
pub fn prepare_html_for(slug: &str, html: &str, apply_override: bool) -> String {
    let html = prepare_html(html);
    if !apply_override {
        return html;
    }
    let Some(css) = override_css(slug) else {
        return html;
    };
    inject_override(slug, &html, &css)
}

#[cfg(test)]
mod tests {
    /// Issue #574: a real 1600WP draft's attestation dates must reach the
    /// printed combs (p1c62-p1c67) through the screen print field-map path:
    /// `print_slug_for` -> `print_map` -> `filled_document_with_receipt` ->
    /// `prepare_html_for` -> `staticize`.
    #[test]
    fn attestation_dates_of_1600wp_print_in_their_comb_slots() {
        crate::bir_module::use_ephemeral_database();
        let profile: bir_core::profile::TaxpayerProfile =
            serde_json::from_value(serde_json::json!({
                "id": null,
                "full_name": "Sample Racing Club",
                "tin": {"segment1": "123", "segment2": "456", "segment3": "788", "branch": "00000"},
                "rdo_code": "039",
                "line_of_business": "Race track",
                "registered_address": "123 Sample St Quezon City",
                "zip_code": "1100",
                "phone": "0281234567",
                "email": "sample.club@example.com",
                "default_form_type": "1600WP",
                "taxpayer_type": "Corporation"
            }))
            .unwrap();
        let mut draft =
            bir_core::forms::form_1600wp::Form1600WpDraft::new_from_profile(&profile, 2025, 6);
        draft.day = 15;
        let draft = serde_json::to_value(&draft).expect("the draft serializes");
        let kind = bir_core::forms::agent::AgentFormKind::Queueable(
            bir_core::forms::queueable::QueueableKind::Form1600WP,
        );
        let slug =
            crate::bir_module::print_slug_for(kind.form_code()).expect("1600WP has a print sheet");
        let (fields, _, _) = crate::bir_module::with_database(|db| {
            crate::screen_form_module::print_map(db, kind, &draft)
        })
        .expect("the screen print map builds");
        assert_eq!(
            fields.get("derived:att_from_mm").map(String::as_str),
            Some("06"),
            "the derivation itself must write the attestation month"
        );
        let html = bir_print::frozen_html::filled_document_with_receipt(slug, &fields, None)
            .expect("the 1600WP document must build");
        let printed = crate::static_html::staticize(&super::prepare_html_for(slug, &html, true));
        let slot = |cell: &str, index: usize| -> Option<String> {
            let marker = format!("id=\"{cell}-i{index}\"");
            let at = printed.find(&marker)?;
            let rest = &printed[at..];
            let open = rest.find('>')? + 1;
            let close = rest[open..].find('<')? + open;
            Some(rest[open..close].trim().to_string())
        };
        let digits = |cell: &str, count: usize| -> String {
            (0..count)
                .map(|index| slot(cell, index).unwrap_or_default())
                .collect()
        };
        assert_eq!(digits("p1c62", 2), "06", "attestation From month comb");
        assert_eq!(digits("p1c63", 2), "15", "attestation From day comb");
        assert_eq!(digits("p1c64", 4), "2025", "attestation From year comb");
        assert_eq!(digits("p1c65", 2), "06", "attestation To month comb");
        assert_eq!(digits("p1c66", 2), "15", "attestation To day comb");
        assert_eq!(digits("p1c67", 4), "2025", "attestation To year comb");
    }

    #[test]
    fn every_staticized_sheet_of_a_test_send_print_carries_the_warning() {
        let fields = std::collections::BTreeMap::new();
        let html = bir_print::frozen_html::filled_document_test_send("2552-2018", &fields).unwrap();
        let out = crate::static_html::staticize(&super::prepare_html(&html));
        let sheets = out.matches("<div class=\"sheet").count();
        assert!(sheets > 1, "2552 is a multi-page form");
        assert_eq!(out.matches("class=\"test-send-warning\"").count(), sheets);
        let first_sheet = out.find("<div class=\"sheet").unwrap();
        let warning = out[first_sheet..]
            .find("class=\"test-send-warning\"")
            .unwrap();
        let page = out[first_sheet..].find("<div class=\"page").unwrap();
        assert!(
            warning < page,
            "the warning sits in the sheet margin, before the form page"
        );
    }

    #[test]
    fn paper_css_is_exactly_the_real_filings_css() {
        let fields = std::collections::BTreeMap::new();
        let html = bir_print::frozen_html::filled_document("1601c-2018", &fields).unwrap();
        let out = super::prepare_html(&html);
        assert!(!out.contains("test-send-warning"));
        assert!(
            out.contains("body>:not(.sheet){display:none !important}"),
            "{out}"
        );
        assert!(!out.contains("body>:not(.sheet):not"), "{out}");
    }

    #[test]
    fn override_lands_after_the_paper_css_inside_head() {
        let html = super::prepare_html(
            "<html><head><style>@page{size:612pt 936pt}</style></head><body></body></html>",
        );
        let out = super::inject_override("bir-1701", &html, ".x{top:1pt}");
        let tag = out
            .find("<style id=\"form-override\" data-slug=\"bir-1701\">.x{top:1pt}</style>")
            .unwrap();
        assert!(out.find("id=\"preview-paper\"").unwrap() < tag);
        assert!(tag < out.find("</head>").unwrap());
    }

    #[test]
    fn every_print_override_is_compiled_in_unchanged() {
        // What Android reads must be the folder's files, all of them, byte for byte.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../print-overrides");
        let mut slugs = Vec::new();
        for entry in std::fs::read_dir(&dir).expect("print-overrides/") {
            let path = entry.expect("entry").path();
            if path.extension().is_some_and(|ext| ext == "css") {
                let slug = path.file_stem().unwrap().to_str().unwrap().to_owned();
                let file = std::fs::read_to_string(&path).expect("stylesheet");
                assert_eq!(super::embedded::css(&slug), Some(file.as_str()), "{slug}");
                slugs.push(slug);
            }
        }
        assert!(!slugs.is_empty(), "no stylesheets in {}", dir.display());
        assert_eq!(super::embedded::SHEETS.len(), slugs.len());
        // Sorted, so the lookup's binary search finds every one.
        assert!(super::embedded::SHEETS.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(super::embedded::css("no-such-slug-xyz"), None);
    }

    #[test]
    fn missing_override_file_is_a_no_op() {
        let html = "<html><head></head><body></body></html>";
        assert_eq!(
            super::prepare_html_for("no-such-slug-xyz", html, true),
            super::prepare_html(html)
        );
    }

    #[test]
    fn overrides_env_override_wins_over_the_packaged_layout() {
        let tag = format!("bir-shell-overrides-{}", std::process::id());
        let root = std::env::temp_dir().join(tag);
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("install-dir");
        std::fs::create_dir_all(bin.join("print-overrides")).expect("packaged overrides");
        let exe = bin.join("bir");
        std::fs::write(&exe, "").expect("exe");

        let chosen = std::path::PathBuf::from("/override/print-overrides");
        assert_eq!(
            super::overrides_dir_from(Some(chosen.clone().into_os_string()), Some(exe)),
            chosen
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn eight_sheets_print_no_non_figure_value_below_the_floor() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let rows = crate::print_fonts::probe_all(&root).expect("eight sheets render");
        assert!(rows.len() > 100, "{} filled values measured", rows.len());
        let below: Vec<String> = rows
            .iter()
            .filter(|row| {
                !row.figure && crate::print_fonts::below_floor_hundredths(row.effective_pt)
            })
            .take(20)
            .map(|row| {
                format!(
                    "{} {} [{}] {:.2}pt effective",
                    row.slug, row.id, row.key, row.effective_pt
                )
            })
            .collect();
        assert!(
            below.is_empty(),
            "non-figure values below 7.5pt effective: {}",
            below.join("; ")
        );
        assert!(
            rows.iter().any(|row| {
                row.slug == "2550q-2024" && row.key == "frm2550qv2024:Pg2TaxPayer" && !row.figure
            }),
            "2550Q page-two taxpayer name is measured as text"
        );
    }

    #[test]
    fn eight_sheets_figure_minimums_are_pinned() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let rows = crate::print_fonts::probe_all(&root).expect("eight sheets render");
        let expected: [(&str, f64, &str, &str); 8] = [
            ("1601c-2018", 7.51, "p1c10-s0", "frm1601c:txtYear"),
            ("1602q-2019", 7.51, "p1c101-s10", "frm1602Q:txt25"),
            ("1603q-2018", 7.51, "p1c102-i", "txtTaxAgentNo"),
            (
                "1604f-2018",
                7.51,
                "p1c103-i",
                "frm1604f:txtSched2TaxWheld4",
            ),
            ("1801-2018", 2.54, "p2c140-i", "frm1801v2018:sched1AArea_1"),
            (
                "2200a-2020",
                4.25,
                "p3c103-i",
                "frm2200Av2020:txtSched1_xa_others2_Atc",
            ),
            ("2550m-2007", 7.50, "p1c1-s0", "frm2550m:RtnYear"),
            ("2550q-2024", 7.34, "p2c5", "derived:tin_digits"),
        ];
        for (slug, minimum_pt, id, key) in expected {
            let minimum = rows
                .iter()
                .filter(|row| row.slug == slug && row.figure)
                .min_by(|a, b| {
                    a.effective_pt
                        .partial_cmp(&b.effective_pt)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or_else(|| panic!("{slug}: figure values measured"));
            assert_eq!(
                (minimum.effective_pt * 100.0).round() as i64,
                (minimum_pt * 100.0).round() as i64,
                "{slug}: figure minimum moved from {minimum_pt:.2}pt: {} [{}] {:.2}pt",
                minimum.id,
                minimum.key,
                minimum.effective_pt
            );
            assert_eq!(minimum.id, id, "{slug}: figure minimum field");
            assert_eq!(minimum.key, key, "{slug}: figure minimum writer key");
        }
    }

    #[test]
    fn packaged_overrides_beside_the_executable_are_used() {
        let tag = format!("bir-shell-overrides-pkg-{}", std::process::id());
        let root = std::env::temp_dir().join(tag);
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("install-dir");
        let overrides = bin.join("print-overrides");
        std::fs::create_dir_all(&overrides).expect("packaged overrides");
        let exe = bin.join("bir");
        std::fs::write(&exe, "").expect("exe");

        // The resolver canonicalizes the executable path, so compare against
        // the resolved root (/var -> /private/var on macOS).
        let expected = overrides.canonicalize().unwrap_or(overrides);
        assert_eq!(super::overrides_dir_from(None, Some(exe)), expected);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn assert_band_rows_stay_on_fixed_print_sheets(slug: &str, keys: &[&str]) {
        let fields: std::collections::BTreeMap<String, String> = keys
            .iter()
            .enumerate()
            .map(|(i, key)| ((*key).to_string(), format!("ROW{}X", i + 1)))
            .collect();
        let doc = bir_print::frozen_html::filled_document_with_report(slug, &fields, None)
            .unwrap_or_else(|err| panic!("{slug}: fill failed: {err}"));
        assert!(
            doc.html.contains("page-continuation-band"),
            "{slug}: the overflow fill must produce a cloned-band continuation page"
        );

        // Exercise the same wrapper path the app's print preview and PDF print use.
        let html = crate::static_html::staticize(&super::prepare_html_for(slug, &doc.html, true));
        let marker = "class=\"page page-continuation-band\"";
        let mut from = 0usize;
        let mut count = 0usize;
        while let Some(rel) = html[from..].find(marker) {
            let at = from + rel;
            let sheet_at = html[..at]
                .rfind("<div class=\"sheet")
                .unwrap_or_else(|| panic!("{slug}: band page without a sheet wrapper"));
            let tag_end = html[sheet_at..]
                .find('>')
                .unwrap_or_else(|| panic!("{slug}: unterminated sheet tag"));
            let sheet_tag = &html[sheet_at..sheet_at + tag_end + 1];
            assert!(
                sheet_tag.starts_with("<div class=\"sheet\" "),
                "{slug}: cloned-band pages are fixed paper grids and must not use the flow wrapper: {sheet_tag}"
            );
            count += 1;
            from = at + marker.len();
        }
        assert!(count > 0, "{slug}: no band page in the static print html");
    }

    macro_rules! band_rows_stay_inside_page {
        ($name:ident, $slug:literal, $keys:expr) => {
            #[test]
            fn $name() {
                assert_band_rows_stay_on_fixed_print_sheets($slug, $keys);
            }
        };
    }

    band_rows_stay_inside_page!(
        form_1601eq_band_rows_stay_inside_page,
        "1601eq-2019",
        &["frm1601EQ:txtAtcCd7", "frm1601EQ:txtAtcCd8"]
    );
    band_rows_stay_inside_page!(
        form_1602q_band_rows_stay_inside_page,
        "1602q-2019",
        &["frm1602Q:txtSched2Interest3", "frm1602Q:txtSched2Interest4",]
    );
    band_rows_stay_inside_page!(
        form_1701a_band_rows_stay_inside_page,
        "1701a-2018",
        &[
            "frm1701A:txtmodalPartIVADesc_1C1",
            "frm1701A:txtmodalPartIVADesc_2C1",
        ]
    );
    band_rows_stay_inside_page!(
        form_1702rt_band_rows_stay_inside_page,
        "1702rt-2018c",
        &["frm1702RT:txtPg3Sc2I4.1C1", "frm1702RT:txtPg3Sc2I4.2C1",]
    );
    band_rows_stay_inside_page!(
        form_1707_band_rows_stay_inside_page,
        "1707-2021",
        &["frm1707:txtPg2Pt4S3_1Col1", "frm1707:txtPg2Pt4S3_2Col1"]
    );
    band_rows_stay_inside_page!(
        form_1800_band_rows_stay_inside_page,
        "1800-2018",
        &[
            "frm1800v2018:schedA:txtParticulars5",
            "frm1800v2018:schedA:txtParticulars6",
        ]
    );
    band_rows_stay_inside_page!(
        form_1801_band_rows_stay_inside_page,
        "1801-2018",
        &["frm1801v2018:sched1Oct_3", "frm1801v2018:sched1Oct_4"]
    );
    band_rows_stay_inside_page!(
        form_2000dst_band_rows_stay_inside_page,
        "2000-dst-2018",
        &["frm2000:sched2:txtReceipt3", "frm2000:sched2:txtReceipt4"]
    );
    band_rows_stay_inside_page!(
        form_2000ot_band_rows_stay_inside_page,
        "2000-ot-2018",
        &["frm2000OT:sched1A:txtOCTNo5", "frm2000OT:sched1A:txtOCTNo6"]
    );
    #[test]
    fn form_2551q_band_rows_stay_inside_page() {
        let fields: std::collections::BTreeMap<String, String> = (7..=8)
            .flat_map(|row| {
                [
                    (format!("derived:sched1_atc{row}"), "PT010".to_string()),
                    (format!("txtATCAmt{row}"), format!("ROW{row}X")),
                    (format!("txtATCRate{row}"), "3.0".to_string()),
                    (format!("txtATCDue{row}"), "0.30".to_string()),
                ]
            })
            .collect();
        let doc = bir_print::frozen_html::filled_document_with_report("2551q-2018", &fields, None)
            .expect("2551q-2018: fill failed");
        assert!(
            !doc.html.contains("page-continuation-band"),
            "rows 7 and 8 are inside the expanded schedule, not overflow rows"
        );
        for row in 7..=8 {
            assert!(
                doc.html.contains(&format!("id=\"p2c_amt{row}\"")),
                "row {row} prints inside page 2's expanded schedule"
            );
        }
        let html =
            crate::static_html::staticize(&super::prepare_html_for("2551q-2018", &doc.html, true));
        assert!(html.contains("id=\"p2c_amt7\""));
        assert!(html.contains("id=\"p2c_amt8\""));
    }
    band_rows_stay_inside_page!(
        form_2552_band_rows_stay_inside_page,
        "2552-2018",
        &[
            "frm2552:txtPg2Pt5Sch1Seller6",
            "frm2552:txtPg2Pt5Sch1Seller7",
        ]
    );
}
