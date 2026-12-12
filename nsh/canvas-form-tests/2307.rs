// 2307 sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2307 exists; keep every test here specific to 2307.

    #[test]
    fn parses_2307_cells_with_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "09123456789",
            "email": "e2e@example.com",
            "default_form_type": "2307v2018",
            "taxpayer_type": "Individual"
        }))
        .unwrap();
        let mut draft = bir_core::forms::form_2307::Form2307Draft::new_from_profile(&profile, 2026, 1);
        draft.payee_tin1 = "222".into();
        draft.payee_tin2 = "333".into();
        draft.payee_tin3 = "444".into();
        draft.payee_tin_branch = "00001".into();
        draft.payee_name = "ACME SUPPLIES CO".into();
        draft.payee_registered_address = "9 SUPPLIER ROAD".into();
        draft.payee_zip_code = "3513".into();
        draft.expanded_rows[0].description = "EXPANDED WITHHOLDING ROW 1".into();
        draft.expanded_rows[0].atc = "WI100".into();
        draft.expanded_rows[0].month1 = Some(10_000.0);
        draft.expanded_rows[0].tax_withheld = Some(200.0);
        draft.business_rows[0].description = "BUSINESS TAX ROW 1".into();
        draft.business_rows[0].atc = "WB010".into();
        draft.business_rows[0].month1 = Some(20_000.0);
        draft.business_rows[0].tax_withheld = Some(400.0);
        draft.payor_signatory = bir_core::forms::form_2307::Form2307Signatory {
            name: "JUANA SANTOS".into(),
            title_or_designation: "PRESIDENT".into(),
            tin: "111222333".into(),
            tax_agent_accreditation_number: "TA-PAYOR-001".into(),
            tax_agent_date_of_issue: "01/15/2025".into(),
            tax_agent_date_of_expiry: "01/15/2028".into(),
        };
        draft.recompute();
        let fields = draft.to_print_field_map();
        // The tax-agent dates reach the sheet as three MM/DD/YYYY parts.
        assert_eq!(fields.get("derived:payor_issue_mm").map(String::as_str), Some("01"));
        assert_eq!(fields.get("derived:payor_issue_dd").map(String::as_str), Some("15"));
        assert_eq!(fields.get("derived:payor_issue_yyyy").map(String::as_str), Some("2025"));
        let html = bir_print::frozen_html::filled_document("2307-2018", &fields).unwrap();
        let prepared = bir_app_api::print_sheet::prepare_html_for("2307-2018", &html, true);
        let static_html = bir_app_api::static_html::staticize(&prepared);
        let writers = bir_print::frozen_html::cell_writer_map("2307-2018");
        let doc = parse_with_writers(&static_html, &writers);
        assert_eq!(doc.unread, None, "2307 has unread words: {:?}", doc.unread);
        assert!(!doc.sheets.is_empty());
        assert!(doc.sheets.iter().all(|s| !s.flow), "2307 must have no flow sheets");
        let p1 = &doc.sheets[0].pages[0];
        assert!(p1.cells.iter().any(|c| !c.writer_key.is_empty()), "p1 has writer keys");
        // The three parts of the payor's date of issue land in their own writer-keyed cells.
        for (key, value) in [
            ("derived:payor_issue_mm", "01"),
            ("derived:payor_issue_dd", "15"),
            ("derived:payor_issue_yyyy", "2025"),
        ] {
            let cell = p1
                .cells
                .iter()
                .find(|c| c.writer_key == key)
                .unwrap_or_else(|| panic!("a cell carries {key}"));
            let text = p1
                .fields
                .iter()
                .filter(|f| {
                    f.x >= cell.x && f.x < cell.x + cell.w && f.y >= cell.y && f.y < cell.y + cell.h
                })
                .map(|f| f.text.as_str())
                .collect::<String>();
            assert!(text.contains(value), "{key} prints {value} in its cell, got {text:?}");
        }
    }
