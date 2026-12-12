// 2553 sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2553 exists; keep every test here specific to 2553.

    #[test]
    fn parses_2553_fields_and_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "SPECIAL ECONOMIC ZONE ENTERPRISE",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "8123456",
            "email": "juana@example.com",
            "default_form_type": "2553",
            "taxpayer_type": "Individual"
        }))
        .expect("valid profile");
        let mut draft = bir_core::forms::form_2553::Form2553Draft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.number_of_attached_sheets = 12;
        draft.tax_treaty = bir_core::forms::form_2553::Form2553TaxTreaty::SpecialRate;
        draft.schedule = vec![
            bir_core::forms::form_2553::Form2553AtcRow {
                description: "Philippine Amusement and Gaming Corp. (Pagcor)".into(),
                atc_code: "OT010".into(),
                taxable_amount: 12_345_678.90,
                tax_rate: 5.0,
                tax_due: 617_283.95,
            },
        ];
        draft.tax_paid_previous = 50_000.00;
        draft.creditable_tax_withheld = 25_000.00;
        draft.recompute();

        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2553-1999", &map)
            .expect("filled 2553 document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2553-1999",
            &html,
            true,
        ));
        let writers = bir_print::frozen_html::cell_writer_map("2553-1999");
        assert!(!writers.is_empty(), "2553's writer-cells.json must map");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "every word of a plain 2553 is a caption or a field");
        assert_eq!(doc.sheets.len(), 1, "2553 is a one-page form");
        assert!(!doc.sheets[0].flow, "2553 sheet must not be a flow sheet");

        let page1 = &doc.sheets[0].pages[0];
        let joined: String = page1
            .fields
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        for expected in [
            "JUANA SANTOS",
            "QUEZON CITY",
            "SPECIAL ECONOMIC ZONE",
            "SPECIAL RATE",
            "12,345,678",
            "617,283",
            "50,000",
            "25,000",
            "75,000",
            "542,283",
        ] {
            assert!(
                joined.contains(expected),
                "expected {expected:?} among 2553 parsed fields: {joined}"
            );
        }
        assert!(
            !page1.cells.is_empty(),
            "2553 page 1 must emit cells with writer keys"
        );
        for c in &page1.cells {
            assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
        }
        let path_count = page1.rules.iter().filter(|r| !r.path.is_empty()).count();
        assert!(path_count > 0, "2553 page 1 must parse SVG <path> rules");
        let peso = page1
            .fields
            .iter()
            .find(|f| f.text == "12,345,678")
            .expect("14C peso part");
        let cents = page1
            .fields
            .iter()
            .find(|f| f.text == "90" && (f.y - peso.y).abs() < 2.0)
            .expect("14C cents part");
        assert!(
            peso.x + peso.w <= cents.x + 0.5,
            "14C peso ({}..{}) must not overlap cents ({}..{})",
            peso.x,
            peso.x + peso.w,
            cents.x,
            cents.x + cents.w
        );
    }
