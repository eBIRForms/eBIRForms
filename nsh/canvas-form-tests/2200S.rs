    #[test]
    fn parses_2200s_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm2200S:txtSalesValue0".to_owned(), "2345678.90".to_owned());
        fields.insert("frm2200S:txtVolumeRemovals0".to_owned(), "12345.678".to_owned());
        let raw = bir_print::frozen_html::filled_document("2200s-2018", &fields)
            .expect("filled 2200s-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2200s-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("2200s-2018");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "2200S must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "2200S has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "2200S must have no flow sheets");
        let page2_text: String = doc.sheets[1].pages[0]
            .fields
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(page2_text.contains("2345678.90") || page2_text.contains("2,345,678.90"), "page 2 missing sales value: {page2_text}");
    }
