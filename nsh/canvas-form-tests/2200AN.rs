// 2200AN sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2200AN exists; keep every test here specific to 2200AN.

    #[test]
    fn parses_2200an_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm2200ANv2018:txtSheets".to_owned(), "4".to_owned());
        fields.insert("frm2200ANv2018:txt17A".to_owned(), "123456.78".to_owned());
        fields.insert("frm2200ANv2018:txt17B".to_owned(), "23456.78".to_owned());
        let raw = bir_print::frozen_html::filled_document("2200an-2018", &fields)
            .expect("filled 2200an-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2200an-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("2200an-2018");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "2200AN must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "2200AN has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "2200AN must have no flow sheets");
    }
