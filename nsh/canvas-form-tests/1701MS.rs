// 1701MS sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1701MS exists; keep every test here specific to 1701MS.

    #[test]
    fn parses_1701ms_cells_with_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS GENERAL MERCHANDISE TRADING CORPORATION",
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
        let mut draft =
            bir_core::forms::form_1701ms::Form1701MsDraft::new_from_profile(&profile, 2026);
        draft.is_amended = true;
        draft.recompute();
        let fields = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("1701ms-2024", &fields).unwrap();
        let prepared = bir_app_api::print_sheet::prepare_html_for("1701ms-2024", &html, true);
        let static_html = bir_app_api::static_html::staticize(&prepared);
        let writers = bir_print::frozen_html::cell_writer_map("1701ms-2024");
        let doc = parse_with_writers(&static_html, &writers);
        assert_eq!(doc.unread, None, "1701MS has unread words: {:?}", doc.unread);
        assert_eq!(doc.sheets.len(), 2);
        assert!(!doc.sheets[0].flow);
        assert!(!doc.sheets[1].flow);
        let p1 = &doc.sheets[0].pages[0];
        let p2 = &doc.sheets[1].pages[0];
        assert!(p1.cells.iter().any(|c| !c.writer_key.is_empty()), "p1 has writer keys");
        assert!(p2.cells.iter().any(|c| !c.writer_key.is_empty()), "p2 has writer keys");
    }
