// 2200A sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2200A exists; keep every test here specific to 2200A.

    #[test]
    fn parses_2200a_whole_with_filled_values() {
        let mut values = std::collections::BTreeMap::new();
        values.insert("frm2200Av2020:tinA".into(), "000".into());
        values.insert("frm2200Av2020:tinB".into(), "123".into());
        values.insert("frm2200Av2020:tinC".into(), "453".into());
        values.insert("frm2200Av2020:branchCode".into(), "00000".into());
        values.insert("frm2200Av2020:rdoCode".into(), "039".into());
        values.insert("frm2200Av2020:registeredName".into(), "JUANA SANTOS".into());
        values.insert("frm2200Av2020:registeredAddress".into(), "QUEZON CITY".into());
        values.insert("frm2200Av2020:zipCode".into(), "1100".into());
        values.insert("frm2200Av2020:txtSheets".into(), "4".into());
        values.insert("frm2200Av2020:txtLess_Balance".into(), "123456.78".into());
        values.insert("frm2200Av2020:txtLess_Excise".into(), "23456.78".into());
        let html = bir_print::frozen_html::filled_document("2200a-2020", &values)
            .expect("2200a filled_document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2200a-2020", &html, true),
        );
        let doc = parse(&html);
        assert_eq!(doc.unread, None, "2200A has unread elements: {:?}", doc.unread);
        assert_eq!(doc.sheets.len(), 3, "expected 3 sheets for 2200A");
        assert!(doc.sheets.iter().all(|s| !s.flow));
        assert!(doc.sheets.iter().all(|s| s.pages.len() == 1));
    }
