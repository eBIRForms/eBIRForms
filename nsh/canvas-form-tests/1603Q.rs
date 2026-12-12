// 1603Q sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1603Q exists; keep every test here specific to 1603Q.

    #[test]
    fn parses_1603q_cells_with_writer_keys() {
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
        let mut draft = bir_core::forms::form_1603q::Form1603QDraft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.any_tax_withheld = Some(true);
        draft.number_of_attached_sheets = 2;
        draft.category = Some(bir_core::forms::form_1603q::Form1603QCategory::Private);
        draft.monetary_value[0] = 65_000.0;
        draft.tax_remitted_previous = 5_000.0;
        draft.recompute();
        let fields = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("1603q-2018", &fields).unwrap();
        let prepared = bir_app_api::print_sheet::prepare_html_for("1603q-2018", &html, true);
        let static_html = bir_app_api::static_html::staticize(&prepared);
        let writers = bir_print::frozen_html::cell_writer_map("1603q-2018");
        let doc = parse_with_writers(&static_html, &writers);
        assert_eq!(doc.unread, None, "1603Q has unread words: {:?}", doc.unread);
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
        assert_eq!(cell(p1, "p1c15").writer_key, "frm1603Q:txtSheets");
        assert_eq!(cell(p1, "p1c37").writer_key, "frm1603Q:txtTaxpayerName");
        assert_eq!(cell(p1, "p1c61").writer_key, "frm1603Q:txtTax15");
        assert_eq!(cell(p2, "p2c6").writer_key, "frm1603Q:txtPg2TaxpayerName");
        for page in [p1, p2] {
            for c in &page.cells {
                assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
            }
        }
    }
