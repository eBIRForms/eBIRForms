// 2551Q sheet-parser tests. `build.rs` includes this file in sheetdoc.rs's test module
// because nsh/canvas-forms/2551Q exists; keep every test here specific to 2551Q.

    #[test]
    fn parses_2551q_fields() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "09123456789",
            "email": "juana@example.com",
            "default_form_type": "2551Qv2018",
            "taxpayer_type": "Individual"
        })).expect("valid profile");
        let mut draft = bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 3);
        draft.tax_relief = true;
        draft.tax_relief_specification = "1".into(); // choice 1: Special Rate
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let doc = parse(&html);
        let page = &doc.sheets[0].pages[0];
        let p1c42_texts: Vec<String> = page
            .fields
            .iter()
            .filter(|f| f.id.starts_with("p1c42"))
            .map(|f| f.text.clone())
            .collect();
        let combined = p1c42_texts.join("");
        assert_eq!(combined, "SPECIAL RATE", "Item 12A must print text equivalent, not '1'");

        // Now test choice 2: International Tax Treaty
        draft.tax_relief_specification = "2".into();
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let doc = parse(&html);
        let page = &doc.sheets[0].pages[0];
        let treaty_field = page
            .fields
            .iter()
            .find(|f| f.text.contains("INTERNATIONAL TAX TREATY"));
        assert!(
            treaty_field.is_some(),
            "Item 12A must print 'INTERNATIONAL TAX TREATY', not '2'"
        );

        // Test overwide amount (Item 19 negative overpayment) spans union width
        draft.creditable_tax_withheld = 299_999_999_999.99;
        draft.total_tax_credits = 299_999_999_999.99;
        draft.tax_payable = -299_999_999_999.99;
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let doc = parse(&html);
        let page = &doc.sheets[0].pages[0];
        let item19 = page
            .fields
            .iter()
            .find(|f| f.text.contains("-299,999,999,999.99"))
            .expect("Item 19 overwide amount must be present in doc");
        assert_eq!(item19.align, 2, "overwide amount must be right-aligned");
        assert!(item19.w > 90.0, "overwide amount must span across both pesos and centavos: got {}", item19.w);

        // Test Rule 6 multi-line specify strip (Line 1 in cell, Line 2 and Line 3 on strip)
        draft.other_tax_credit = 500.0;
        draft.other_tax_credit_description = "WORDONE WORDTWO WORDTHREE WORDFOUR WORDFIVE WORDSIX".into();
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let doc = parse(&html);
        let page = &doc.sheets[0].pages[0];
        let specify_runs: Vec<&Text> = page
            .fields
            .iter()
            .filter(|f| f.text.contains("WORD"))
            .collect();
        assert!(specify_runs.len() >= 2, "Rule 6 specify must split across cell and strip: found {:?}", specify_runs.iter().map(|f| &f.text).collect::<Vec<_>>());
        for i in 1..specify_runs.len() {
            assert!(specify_runs[i].y > specify_runs[i - 1].y, "continuation lines must be placed below previous lines: {} vs {}", specify_runs[i].y, specify_runs[i - 1].y);
        }
    }

    /// The preview's hit boxes: a filled 2551Q parses its cells with their writer keys —
    /// the TIN's digit groups, the split Calendar/Fiscal charboxes (ticked or not), the money
    /// joins' peso and cent cells, Schedule 1's printed rows, and Item 17's specify box with
    /// the label cut out.
    #[test]
    fn parses_2551q_cells_with_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "09123456789",
            "email": "juana@example.com",
            "default_form_type": "2551Qv2018",
            "taxpayer_type": "Individual"
        })).expect("valid profile");
        let mut draft = bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 3);
        for row in draft.schedule_1.iter_mut() {
            row.taxable_amount = 1000.0;
            row.recompute();
        }
        draft.recompute(None);
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map).expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let writers = bir_print::frozen_html::cell_writer_map("2551q-2018");
        assert!(!writers.is_empty(), "2551Q's writer-cells.json must map");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "every word of a plain 2551Q is a caption or a field");
        let page1 = &doc.sheets[0].pages[0];
        let page2 = &doc.sheets[1].pages[0];
        let key_of = |page: &FormPage, id: &str| -> Option<String> {
            page.cells.iter().find(|c| c.id == id).map(|c| c.writer_key.clone())
        };

        // The TIN's four digit groups [3]-[3]-[3]-[5].
        assert_eq!(key_of(page1, "p1c20").as_deref(), Some("frm2551Qv2018:txtTIN1"));
        assert_eq!(key_of(page1, "p1c22").as_deref(), Some("frm2551Qv2018:txtTIN2"));
        assert_eq!(key_of(page1, "p1c24").as_deref(), Some("frm2551Qv2018:txtTIN3"));
        assert_eq!(key_of(page1, "p1c26").as_deref(), Some("frm2551Qv2018:txtBranchCode"));

        // Calendar vs Fiscal: both boxes, ticked or not.
        assert_eq!(key_of(page1, "p1c7").as_deref(), Some("frm2551Qv2018:forThe_1"));
        assert_eq!(key_of(page1, "p1c8").as_deref(), Some("frm2551Qv2018:forThe_2"));

        // Item 15's money join: the peso and the centavo cell share the one writer key.
        assert_eq!(key_of(page1, "p1c55").as_deref(), Some("frm2551Qv2018:txt15"));
        assert_eq!(key_of(page1, "p1c57").as_deref(), Some("frm2551Qv2018:txt15"));

        // Schedule 1's row 1 (printed cells).
        assert_eq!(key_of(page2, "p2c14").as_deref(), Some("derived:sched1_atc1"));
        assert_eq!(key_of(page2, "p2c15").as_deref(), Some("txtATCAmt1"));
        assert_eq!(key_of(page2, "p2c18").as_deref(), Some("derived:sched1_rate1"));
        assert_eq!(key_of(page2, "p2c20").as_deref(), Some("txtATCDue1"));

        // Item 17's specify box is cut out of its label cell (the label's words are not hit area).
        let specify = page1.cells.iter().find(|c| c.id == "p1c187").expect("p1c187 cell");
        assert_eq!(specify.writer_key, "frm2551Qv2018:txt17Specify");
        let cell = page1.cells.iter().find(|c| c.id == "p1c187").expect("p1c187");
        assert!(cell.x > 100.0 && cell.w < 400.0, "the specify hit box must be the input region, not the whole label line: {:?}", cell);

        // Every emitted box has a positive size.
        for sheet in &doc.sheets {
            for page in &sheet.pages {
                for c in &page.cells {
                    assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
                }
            }
        }
    }
