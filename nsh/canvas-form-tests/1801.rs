// 1801 sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1801 exists; keep every test here specific to 1801.

    #[test]
    fn parses_1801_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm1801v2018:txtRealProp_A".to_owned(), "12345678.90".to_owned());
        fields.insert("frm1801v2018:txtPersonalProp_A".to_owned(), "2345678.90".to_owned());
        let raw = bir_print::frozen_html::filled_document("1801-2018", &fields)
            .expect("filled 1801-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("1801-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("1801-2018");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "1801 must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "1801 has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "1801 must have no flow sheets");
        assert!(
            doc.sheets[1].pages[0].fields.iter().any(|t| t.text.contains("12345678.90")),
            "expected Real Properties amount on page 2"
        );
    }
