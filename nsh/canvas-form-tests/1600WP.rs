// 1600WP sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1600WP exists; keep every test here specific to 1600WP.

    #[test]
    fn parses_1600wp_cells_with_writer_keys() {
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
        let mut draft = bir_core::forms::form_1600wp::Form1600WpDraft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.number_of_attached_sheets = 2;
        draft.taxes_withheld = Some(true);
        draft.set_agent_category(bir_core::forms::form_1600wp::Form1600WpAgentCategory::Private);
        draft.tax_remitted_previous = 12_345.67;
        draft.recompute();
        let fields = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("1600wp-2010", &fields).unwrap();
        let prepared = bir_app_api::print_sheet::prepare_html_for("1600wp-2010", &html, true);
        let static_html = bir_app_api::static_html::staticize(&prepared);
        let writers = bir_print::frozen_html::cell_writer_map("1600wp-2010");
        let doc = parse_with_writers(&static_html, &writers);
        assert_eq!(doc.unread, None, "1600WP has unread words: {:?}", doc.unread);
        assert_eq!(doc.sheets.len(), 1);
        assert!(!doc.sheets[0].flow);
        let page = &doc.sheets[0].pages[0];
        let cell = |id: &str| page.cells.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("missing cell {id}"));
        assert_eq!(cell("p1c5").writer_key, "frm1600WP:AmendedReturn_1");
        assert_eq!(cell("p1c7").writer_key, "frm1600WP:txtSheets");
        assert_eq!(cell("p1c21").writer_key, "frm1600WP:txtTaxpayerName");
        assert_eq!(cell("p1c52").writer_key, "frm1600WP:txtTax13");
        for c in &page.cells {
            assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
        }
        let texts: Vec<&str> = page.fields.iter().map(|f| f.text.as_str()).collect();
        assert!(texts.contains(&"JUANA SANTOS"), "taxpayer name missing");
        assert!(texts.contains(&"12,345.67"), "Item 13 amount missing");
    }
