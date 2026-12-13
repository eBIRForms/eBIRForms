    #[test]
    fn parses_1706_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm1706:txtDateMonth".to_owned(), "01".to_owned());
        fields.insert("frm1706:txtDateDay".to_owned(), "15".to_owned());
        fields.insert("frm1706:txtDateYear".to_owned(), "2026".to_owned());
        fields.insert("frm1706:txtSheets".to_owned(), "4".to_owned());
        fields.insert("frm1706:txtSellerName".to_owned(), "JUANA SANTOS".to_owned());
        fields.insert("frm1706:txtBuyerAddress".to_owned(), "MAKATI CITY".to_owned());
        fields.insert("frm1706:txtLocation".to_owned(), "BARANGAY SAN ANTONIO, MAKATI CITY".to_owned());
        fields.insert("frm1706:txtSelling".to_owned(), "2345678.90".to_owned());
        fields.insert("frm1706:txtLess".to_owned(), "12345.67".to_owned());
        let raw = bir_print::frozen_html::filled_document("1706-2018", &fields)
            .expect("filled 1706-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("1706-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("1706-2018");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "1706 must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "1706 has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "1706 must have no flow sheets");
    }
