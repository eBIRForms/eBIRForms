// 1800 sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1800 exists; keep every test here specific to 1800.

    #[test]
    fn parses_1800_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm1800v2018:txtSheets".to_owned(), "4".to_owned());
        fields.insert(
            "frm1800v2018:txtDeductionTitle28".to_owned(),
            "MORTGAGE ENCUMBRANCE ASSUMED BY DONEE ON REAL PROPERTY LOCATED IN QUEZON CITY METRO MANILA".to_owned(),
        );
        let raw = bir_print::frozen_html::filled_document("1800-2018", &fields)
            .expect("filled 1800-2018 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("1800-2018", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("1800-2018");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "1800 must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "1800 has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "1800 must have no flow sheets");
        let ded = doc.sheets[1].pages[0]
            .fields
            .iter()
            .find(|t| t.text.contains("MORTGAGE"))
            .expect("Deduction row 1 title on page 2");
        assert!(
            ded.text.contains('\n'),
            "expected two-line wrap in p2c22, got {:?}",
            ded.text
        );
        assert!(ded.line_height > 0.0, "expected positive line_height on wrapped field");
    }
