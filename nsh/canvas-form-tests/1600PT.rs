// 1600PT sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1600PT exists; keep every test here specific to 1600PT.

    #[test]
    fn parses_1600pt_cells_with_writer_keys() {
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
        let mut draft = bir_core::forms::form_1600pt::Form1600PtDraft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.taxes_withheld = true;
        draft.number_of_attached_sheets = 2;
        draft.agent_category = Some(bir_core::forms::form_1600pt::Form1600PtAgentCategory::Private);
        draft.tax_remitted_previous = 12_345.67;
        draft.other_payments = 5_000.0;
        draft.recompute();
        let fields = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("1600-pt-2018", &fields).unwrap();
        let prepared = bir_app_api::print_sheet::prepare_html_for("1600-pt-2018", &html, true);
        let static_html = bir_app_api::static_html::staticize(&prepared);
        let writers = bir_print::frozen_html::cell_writer_map("1600-pt-2018");
        let doc = parse_with_writers(&static_html, &writers);
        assert_eq!(doc.unread, None, "1600PT has unread words: {:?}", doc.unread);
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
        assert_eq!(cell(p1, "p1c9").writer_key, "frm1600PT:txtPg1I4NoOfSheets");
        assert_eq!(
            cell(p1, "p1c26").writer_key,
            "frm1600PT:txtPg1Pt1I7WithholdingAgentsName"
        );
        assert_eq!(
            cell(p1, "p1c104").writer_key,
            "frm1600PT:txtPg1P2I19TaxRemittedInRtrn"
        );
        assert_eq!(
            cell(p2, "p2c6").writer_key,
            "frm1600PT:txtPg2RegisteredName"
        );
        assert!(cell(p1, "p1c26").w > 0.0 && cell(p1, "p1c26").h > 0.0);
    }
