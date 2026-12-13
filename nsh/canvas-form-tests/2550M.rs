// 2550M sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2550M exists; keep every test here specific to 2550M.

    #[test]
    fn parses_2550m_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm2550m:txtSheets".to_owned(), "4".to_owned());
        fields.insert("frm2550m:txtTax12A".to_owned(), "1234567.89".to_owned());
        fields.insert("frm2550m:txtTax14".to_owned(), "234567.89".to_owned());
        let raw = bir_print::frozen_html::filled_document("2550m-2007", &fields)
            .expect("filled 2550m-2007 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2550m-2007", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("2550m-2007");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "2550M must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "2550M has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "2550M must have no flow sheets");
    }
