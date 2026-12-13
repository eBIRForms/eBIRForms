// 1601EQ sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1601EQ exists; keep every test here specific to 1601EQ.

    #[test]
    fn parses_1601eq_cells_with_writer_keys() {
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
        let mut draft = bir_core::forms::form_1601eq::Form1601EqDraft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.any_tax_withheld = Some(true);
        draft.number_of_attached_sheets = 2;
        draft.category = Some(bir_core::forms::form_1601eq::Form1601EqCategory::Private);
        draft.remittance_first_month = 12_345.67;
        draft.remittance_second_month = 5_000.0;
        draft.recompute();
        let fields = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("1601eq-2019", &fields).unwrap();
        let prepared = bir_app_api::print_sheet::prepare_html_for("1601eq-2019", &html, true);
        let static_html = bir_app_api::static_html::staticize(&prepared);
        let writers = bir_print::frozen_html::cell_writer_map("1601eq-2019");
        let doc = parse_with_writers(&static_html, &writers);
        assert_eq!(doc.unread, None, "1601EQ has unread words: {:?}", doc.unread);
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
        assert_eq!(cell(p1, "p1c9").writer_key, "frm1601EQ:txtNoSheets");
        assert_eq!(cell(p1, "p1c30").writer_key, "frm1601EQ:txtTaxpayerName");
        assert_eq!(cell(p1, "p1c107").writer_key, "frm1601EQ:txtTax20");
        assert!(!p2.rules.is_empty());
        assert!(cell(p1, "p1c30").w > 0.0 && cell(p1, "p1c30").h > 0.0);
    }
