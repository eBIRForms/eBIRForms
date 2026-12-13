// 2200M sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2200M exists; keep every test here specific to 2200M.

    #[test]
    fn parses_2200m_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm2200M:txtSheets".to_owned(), "4".to_owned());
        fields.insert("frm2200M:txtSched1_PlaceOfRemoval1".to_owned(), "NORTHERN LUZON MINERAL ZONE".to_owned());
        fields.insert("frm2200M:txtSched1_VOMRITaxableA1".to_owned(), "2345678.90".to_owned());
        fields.insert("frm2200M:txtSched1_VOMRIExemptB1".to_owned(), "1111111.01".to_owned());
        let raw = bir_print::frozen_html::filled_document("2200m-2018", &fields)
            .expect("filled 2200m-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2200m-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("2200m-2018");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "2200M must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "2200M has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "2200M must have no flow sheets");
        let place = doc.sheets[1].pages[0].fields.iter().find(|t| t.text.contains("NORTHERN"))
            .expect("Place of Removal text on page 2");
        assert!(place.text.contains('\n'), "expected two-line wrap in p2c23, got {:?}", place.text);
        assert!(place.line_height > 0.0, "expected positive line_height on wrapped field");
    }
