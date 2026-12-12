// 2000 sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2000 exists; keep every test here specific to 2000.

    #[test]
    fn parses_2000_fields_and_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "8123456",
            "email": "juana@example.com",
            "default_form_type": "2000",
            "taxpayer_type": "Individual"
        }))
        .expect("valid profile");
        let mut draft = bir_core::forms::form_2000::Form2000Draft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.number_of_attached_sheets = 4;

        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2000-dst-2018", &map)
            .expect("filled 2000 document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2000-dst-2018",
            &html,
            true,
        ));
        let writers = bir_print::frozen_html::cell_writer_map("2000-dst-2018");
        assert!(!writers.is_empty(), "2000 writer-cells.json must map");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "every word of a plain 2000 is a caption or a field");
        assert_eq!(doc.sheets.len(), 2, "2000 is a two-page form");
        for (i, sheet) in doc.sheets.iter().enumerate() {
            assert!(!sheet.flow, "2000 sheet {} must not be a flow sheet", i + 1);
        }

        let page1 = &doc.sheets[0].pages[0];
        let joined: String = page1
            .fields
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join("");
        for expected in ["JUANA", "SANTOS", "QUEZON", "CITY", "039", "1100", "4"] {
            assert!(
                joined.contains(expected),
                "expected {expected:?} among 2000 page 1 parsed fields: {joined}"
            );
        }
        assert!(
            !page1.cells.is_empty(),
            "2000 page 1 must emit cells with writer keys"
        );
        for c in &page1.cells {
            assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
        }
    }
