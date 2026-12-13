// 2550Q sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2550Q exists; keep every test here specific to 2550Q.

    #[test]
    fn parses_2550q_cells_with_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "09123456789",
            "email": "e2e@example.com",
            "default_form_type": "2551Qv2018",
            "taxpayer_type": "Individual"
        }))
        .unwrap();
        let mut draft = bir_core::forms::form_2550q::Form2550QDraft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.recompute();
        let fields = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2550q-2024", &fields).unwrap();
        let prepared = bir_app_api::print_sheet::prepare_html_for("2550q-2024", &html, true);
        let static_html = bir_app_api::static_html::staticize(&prepared);
        let writers = bir_print::frozen_html::cell_writer_map("2550q-2024");
        let doc = parse_with_writers(&static_html, &writers);
        assert_eq!(doc.unread, None, "2550Q has unread words: {:?}", doc.unread);
        assert_eq!(doc.sheets.len(), 2);
        assert!(doc.sheets.iter().all(|s| !s.flow));
        for (i, s) in doc.sheets.iter().enumerate() {
            assert!(s.pages[0].cells.iter().any(|c| !c.writer_key.is_empty()), "p{} has writer keys", i + 1);
        }
    }
