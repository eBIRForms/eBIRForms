// 0605 sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/0605 exists; keep every test here specific to 0605.

    #[test]
    fn parses_0605_cells_with_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "0287654321",
            "email": "e2e@example.com",
            "default_form_type": "0605v1999",
            "taxpayer_type": "Individual"
        }))
        .expect("valid profile");
        let mut draft =
            bir_core::forms::form_0605::Form0605Draft::new_from_profile(&profile, 2026, 1);
        draft.quarter = 2;
        draft.number_of_sheets = 2;
        draft.item_19_basic_tax_or_payment = 123_456_789.45;
        draft.item_20a_surcharge = 12_345.67;
        draft.item_20b_interest = 6_789.10;
        draft.item_20c_compromise = 5_000.00;
        draft.recompute();
        let map = draft.to_bir_field_map();
        let html =
            bir_print::frozen_html::filled_document("0605-1999", &map).expect("filled document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("0605-1999", &html, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("0605-1999");
        assert!(!writers.is_empty(), "0605's writer-cells.json must map");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "every word of a plain 0605 is a caption or a field");
        assert_eq!(doc.sheets.len(), 1, "0605 has one printed sheet");
        assert!(!doc.sheets[0].flow, "0605 is not a flow sheet");
        let page1 = &doc.sheets[0].pages[0];
        let key_of = |id: &str| -> Option<String> {
            page1.cells.iter().find(|c| c.id == id).map(|c| c.writer_key.clone())
        };
        assert_eq!(key_of("p1c1").as_deref(), Some("frm0605:itemFiscalStartMonth:_1"));
        assert_eq!(key_of("p1c6").as_deref(), Some("itemQuarter_2"));
        assert_eq!(key_of("p1c12").as_deref(), Some("frm0605:txtNoOfSheets"));
        assert_eq!(key_of("p1c30").as_deref(), Some("frm0605:txtRDOCode"));
        assert_eq!(key_of("p1c35").as_deref(), Some("frm0605:txtTaxPayerName"));
        assert_eq!(key_of("p1c56").as_deref(), Some("frm0605:txtTax19"));
        assert_eq!(key_of("p1c58").as_deref(), Some("frm0605:txtTax20A"));
        assert_eq!(key_of("p1c59").as_deref(), Some("frm0605:txtTax20B"));
        assert_eq!(key_of("p1c60").as_deref(), Some("frm0605:txtTax20C"));
        assert_eq!(key_of("p1c57").as_deref(), Some("frm0605:txtTax20D"));
        assert_eq!(key_of("p1c61").as_deref(), Some("frm0605:txtTax21"));
        let field_texts: String = page1
            .fields
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        for expected in [
            "1 2 2 0 2 6",
            "0 2",
            "0 0 0 1 2 3 4 5 3 0 0 0 0 0",
            "0 3 9",
            "RETAIL",
            "JUANA SANTOS",
            "0287654321",
            "1 1 0 0",
            "QUEZON CITY",
            "123,456,789",
            "45",
        ] {
            assert!(
                field_texts.contains(expected),
                "expected {expected:?} in parsed 0605 fields: {field_texts:?}"
            );
        }
        for c in &page1.cells {
            assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
        }
    }
