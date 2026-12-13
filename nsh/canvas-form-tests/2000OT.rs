// 2000OT sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2000OT exists; keep every test here specific to 2000OT.

    #[test]
    fn parses_2000ot_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm2000OT:txtSheets".to_owned(), "04".to_owned());
        fields.insert("frm2000OT:txtTaxpayerName".to_owned(), "JUANA SANTOS".to_owned());
        fields.insert("frm2000OT:txtTax18".to_owned(), "12345.67".to_owned());
        fields.insert("frm2000OT:sched1A:txtOCTNo0".to_owned(), "TCT-123456".to_owned());
        let raw = bir_print::frozen_html::filled_document("2000-ot-2018", &fields)
            .expect("filled 2000-ot-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2000-ot-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("2000-ot-2018");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "2000OT must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "2000OT has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "2000OT must have no flow sheets");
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
        assert!(page2_text.contains("TCT-123456"), "page 2 missing schedule 1A OCT no: {page2_text}");
    }
