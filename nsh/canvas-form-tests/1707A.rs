// 1707A sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1707A exists; keep every test here specific to 1707A.

    #[test]
    fn parses_1707a_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm1707Av2021:txtI3Sheets".to_owned(), "04".to_owned());
        fields.insert("frm1707Av2021:txtI8RegisteredName".to_owned(), "JUANA SANTOS".to_owned());
        fields.insert("frm1707Av2021:txtI12TotalCapitalGains".to_owned(), "1234567.89".to_owned());
        fields.insert("frm1707Av2021:txtS1C2NameOfCorporateStockI1".to_owned(), "AYALA LAND INC.".to_owned());
        let raw = bir_print::frozen_html::filled_document("1707a-2021", &fields)
            .expect("filled 1707a-2021 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("1707a-2021", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("1707a-2021");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "1707A must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "1707A has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "1707A must have no flow sheets");
        let page1_text: String = doc.sheets[0].pages[0]
            .fields
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(page1_text.contains("JUANA") || page1_text.contains("J U A N A"), "page 1 missing name: {page1_text}");
        let page2_text: String = doc.sheets[1].pages[0]
            .fields
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(page2_text.contains("AYALA LAND"), "page 2 missing schedule 1 stock name: {page2_text}");
    }
