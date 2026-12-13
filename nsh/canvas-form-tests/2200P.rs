// 2200P sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2200P exists; keep every test here specific to 2200P.

    #[test]
    fn parses_2200p_whole_with_filled_values() {
        let mut values = std::collections::BTreeMap::new();
        values.insert("frm2200P:txtTIN1".into(), "000".into());
        values.insert("frm2200P:txtTIN2".into(), "123".into());
        values.insert("frm2200P:txtTIN3".into(), "453".into());
        values.insert("frm2200P:txtBranchCode".into(), "00000".into());
        values.insert("frm2200P:txtRDOCode".into(), "039".into());
        values.insert("frm2200P:txtTaxpayerName".into(), "JUANA SANTOS".into());
        values.insert("frm2200P:txtAddress".into(), "QUEZON CITY".into());
        values.insert("frm2200P:txtZipCode".into(), "1100".into());
        values.insert("frm2200P:txtPg1P3I17ABalCarriedOver".into(), "123456.78".into());
        values.insert("frm2200P:txtPg1P3I17BCredExciseTax".into(), "23456.78".into());
        values.insert("frm2200P:txtSched1PlaceOfRemoval5".into(), "BATAAN PORT".into());
        values.insert("frm2200P:txtSched1Description26".into(), "JET FUEL".into());
        let html = bir_print::frozen_html::filled_document("2200p-2020", &values)
            .expect("2200p filled_document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2200p-2020", &html, true),
        );
        let doc = parse(&html);
        assert_eq!(doc.unread, None, "2200P has unread elements: {:?}", doc.unread);
        assert_eq!(doc.sheets.len(), 2, "expected 2 sheets for 2200P");
        assert!(doc.sheets.iter().all(|s| !s.flow));
        assert_eq!(doc.sheets[0].pages.len(), 1);
        assert_eq!(doc.sheets[1].pages.len(), 1);
        let p2c85 = doc.sheets[1].pages[0]
            .fields
            .iter()
            .find(|f| f.id == "p2c85-i")
            .expect("p2c85-i present");
        assert_eq!(p2c85.text, "BATAAN\nPORT");
    }
