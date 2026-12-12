// 1701Q sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/1701Q exists; keep every test here specific to 1701Q.

    #[test]
    fn parses_1701q_whole_with_filled_values() {
        let mut values = std::collections::BTreeMap::new();
        values.insert("frm1701q:txtYear".into(), "2026".into());
        values.insert("frm1701q:DateQuarter_1".into(), "true".into());
        values.insert("frm1701q:txtSheets".into(), "2".into());
        values.insert("frm1701q:txtTIN1".into(), "000".into());
        values.insert("frm1701q:txtTIN2".into(), "123".into());
        values.insert("frm1701q:txtTIN3".into(), "453".into());
        values.insert("frm1701q:txtBranchCode".into(), "00000".into());
        values.insert("frm1701q:txtRDOCode".into(), "039".into());
        values.insert("frm1701q:optType_1".into(), "true".into());
        values.insert("frm1701q:txtTaxpayerName".into(), "JUANA SANTOS".into());
        values.insert("frm1701q:txtAddress".into(), "QUEZON CITY".into());
        values.insert("frm1701q:txtZipCode".into(), "1100".into());
        values.insert("frm1701q:txtBirthMonth".into(), "04".into());
        values.insert("frm1701q:txtBirthDay".into(), "15".into());
        values.insert("frm1701q:txtBirthYear".into(), "1985".into());
        values.insert("frm1701q:txtCitizenship".into(), "FILIPINO".into());
        values.insert("frm1701q:optTaxRate_1".into(), "true".into());
        values.insert("frm1701q:optMethodOfDeduction:_1".into(), "true".into());
        values.insert("frm1701q:txt36A".into(), "1234567.89".into());
        values.insert("frm1701q:txt37A".into(), "234567.89".into());
        values.insert("frm1701q:txt39A".into(), "150000.00".into());
        values.insert("frm1701q:txt58A".into(), "45678.90".into());
        let html = bir_print::frozen_html::filled_document("1701q-2018", &values)
            .expect("1701q filled_document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("1701q-2018", &html, true),
        );
        let doc = parse(&html);
        assert_eq!(doc.unread, None, "1701Q has unread elements: {:?}", doc.unread);
        assert_eq!(doc.sheets.len(), 2, "expected 2 sheets for 1701Q");
        assert!(doc.sheets.iter().all(|s| !s.flow));
        assert!(doc.sheets.iter().all(|s| s.pages.len() == 1));
    }
