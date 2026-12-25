// 0619F sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/0619F exists; keep every test here specific to 0619F.

    #[test]
    fn parses_0619f_cells_with_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "0287654321",
            "email": "e2e@example.com",
            "default_form_type": "0619Fv2018",
            "taxpayer_type": "Individual"
        }))
        .expect("valid profile");
        let mut draft =
            bir_core::forms::form_0619f::Form0619FDraft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.any_taxes_withheld = true;
        draft.withholding_agent_category =
            bir_core::forms::form_0619f::WithholdingAgentCategory::Government;
        draft.due_day = Some(10);
        draft.contact_number = "0287654321".to_owned();
        draft.email = "e2e@example.com".to_owned();
        draft.item_13_interest_final_tax_withheld = 12_345_678_901.45;
        draft.item_16_remitted_previously = 2_345_678_901.20;
        draft.recompute();

        let map = draft.to_bir_field_map();
        let html =
            bir_print::frozen_html::filled_document("0619f-2018", &map).expect("filled document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("0619f-2018", &html, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("0619f-2018");
        assert!(!writers.is_empty(), "0619F's writer-cells.json must map");

        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "every word of a plain 0619F is a caption or a field");
        assert_eq!(doc.sheets.len(), 1, "0619F prints on one page");
        assert!(!doc.sheets[0].flow, "0619F sheet must not be a flow sheet");

        let page1 = &doc.sheets[0].pages[0];
        let joined_fields: String = page1.fields.iter().map(|f| f.text.as_str()).collect();
        for expected in [
            "01", "2026", "WB", "X", "000", "123", "453", "00000", "039", "JUANA", "SANTOS",
            "QUEZON", "CITY", "1100", "0287654321", "e2e@example.com", "12345678901", "45",
            "2345678901", "20", "10000000000", "25",
        ] {
            assert!(
                joined_fields.contains(expected),
                "expected {expected:?} among parsed fields; got: {joined_fields}"
            );
        }

        let key_of = |id: &str| -> Option<String> {
            page1.cells.iter().find(|c| c.id == id).map(|c| c.writer_key.clone())
        };
        assert_eq!(key_of("p1c9").as_deref(), Some("frm0619F:txtMonth"));
        assert_eq!(key_of("p1c10").as_deref(), Some("frm0619F:txtYear"));
        assert_eq!(key_of("p1c14").as_deref(), Some("frm0619F:txtDueDay"));
        assert_eq!(key_of("p1c20").as_deref(), Some("frm0619F:txtTaxTypeCode"));
        assert_eq!(key_of("p1c36").as_deref(), Some("frm0619F:txtRDOCode"));
        assert_eq!(key_of("p1c39").as_deref(), Some("frm0619F:txtTaxpayerName"));
        assert_eq!(key_of("p1c58").as_deref(), Some("frm0619F:txtTax13"));
        assert_eq!(key_of("p1c60").as_deref(), Some("frm0619F:txtTax13"));
        assert_eq!(key_of("p1c71").as_deref(), Some("frm0619F:txtTax16"));
        assert_eq!(key_of("p1c73").as_deref(), Some("frm0619F:txtTax16"));
        assert_eq!(key_of("p1c80").as_deref(), Some("frm0619F:txtTax18A"));
        assert_eq!(key_of("p1c82").as_deref(), Some("frm0619F:txtTax18A"));
        assert_eq!(key_of("p1c96").as_deref(), Some("frm0619F:txtTax19"));
        assert_eq!(key_of("p1c98").as_deref(), Some("frm0619F:txtTax19"));

        for c in &page1.cells {
            assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
        }
    }
