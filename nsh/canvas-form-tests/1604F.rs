// 1604F sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1604F exists; keep every test here specific to 1604F.

    #[test]
    fn parses_1604f_cells_with_writer_keys() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm1604f:registeredName".to_owned(), "JUANA SANTOS".to_owned());
        fields.insert("frm1604f:txtPg2TaxpayerName".to_owned(), "AYALA LAND INC.".to_owned());
        fields.insert("derived:address1".to_owned(), "QUEZON CITY".to_owned());
        let raw = bir_print::frozen_html::filled_document("1604f-2018", &fields)
            .expect("filled 1604f-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("1604f-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("1604f-2018");
        assert!(!writers.is_empty(), "writer-cells.json must map for 1604F");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "1604F must have no unread words");
        let all_text: String = doc.sheets.iter()
            .flat_map(|sheet| &sheet.pages)
            .flat_map(|page| &page.fields)
            .map(|field| field.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(all_text.contains("JUANA") || all_text.contains("J U A N A"), "missing the name: {all_text}");
        assert!(all_text.contains("AYALA") || all_text.contains("A Y A L A"), "missing the second value: {all_text}");
        assert!(all_text.contains("QUEZON") || all_text.contains("Q U E Z O N"), "missing the third value: {all_text}");
    }
