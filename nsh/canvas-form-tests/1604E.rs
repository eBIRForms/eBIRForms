// 1604E sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1604E exists; keep every test here specific to 1604E.

    #[test]
    fn parses_1604e_cells_with_writer_keys() {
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
        let mut draft =
            bir_core::forms::form_1604e::Form1604eDraft::new_from_profile(&profile, 2026);
        draft.is_amended = true;
        draft.number_of_attached_sheets = 2;
        draft.recompute();
        let fields = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("1604e-2018", &fields).unwrap();
        let prepared = bir_app_api::print_sheet::prepare_html_for("1604e-2018", &html, true);
        let static_html = bir_app_api::static_html::staticize(&prepared);
        let writers = bir_print::frozen_html::cell_writer_map("1604e-2018");
        let doc = parse_with_writers(&static_html, &writers);
        assert_eq!(doc.unread, None, "1604E has unread words: {:?}", doc.unread);
        assert_eq!(doc.sheets.len(), 2);
        assert!(!doc.sheets[0].flow);
        assert!(!doc.sheets[1].flow);
        let p1 = &doc.sheets[0].pages[0];
        let p2 = &doc.sheets[1].pages[0];
        fn cell<'a>(page: &'a FormPage, id: &str) -> &'a CellBox {
            page.cells
                .iter()
                .find(|c| c.id == id)
                .unwrap_or_else(|| panic!("missing cell {id}"))
        }
        assert_eq!(cell(p1, "p1c8").writer_key, "frm1604e:AmendedRtn_1");
        assert_eq!(cell(p1, "p1c7").writer_key, "frm1604e:txtSheets");
        assert_eq!(cell(p1, "p1c20").writer_key, "frm1604e:txtRDOCode");
        assert_eq!(cell(p2, "p2c6").writer_key, "frm1604e:txtPg2TaxpayerName");
        assert!(cell(p1, "p1c20").w > 0.0 && cell(p1, "p1c20").h > 0.0);
    }
