// 2552 sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2552 exists; keep every test here specific to 2552.

    #[test]
    fn parses_2552_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm2552:txtPg1I3NoOfSheets".to_owned(), "4".to_owned());
        fields.insert("frm2552:txtPg1P2I13TaxDue".to_owned(), "123456.78".to_owned());
        fields.insert("frm2552:txtPg1P2I18CredTaxWthhld".to_owned(), "23456.78".to_owned());
        let raw = bir_print::frozen_html::filled_document("2552-2018", &fields)
            .expect("filled 2552-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2552-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("2552-2018");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "2552 must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "2552 has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "2552 must have no flow sheets");
    }
