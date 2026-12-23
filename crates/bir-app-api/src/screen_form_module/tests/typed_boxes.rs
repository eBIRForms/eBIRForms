//! Boxes the official pages let the filer type and that count in the tax:
//! 1706's fair market value, 2550Q items 35 and 36, 2550M Schedule 4, 1701A
//! items 42 and 51, and the tax already paid on an amended 1707, 1707A or
//! 1702EX. Each is typed, counted, kept when the return is saved and opened
//! again, filed in its own field, printed, and copied into an amended return
//! with the other answers.

use super::row_moves::open_any;
use super::*;

/// What the sheet prints for `writer_key`, pesos and centavos together,
/// without spaces and commas: a comb prints its digits alone.
fn on_paper(code: &str, slug: &str, draft: &Value, writer_key: &str) -> String {
    let map = with_database(|db| print_map(db, kind_of(code)?, draft))
        .unwrap()
        .0;
    let html = bir_print::frozen_html::filled_document(slug, &map).unwrap();
    let cells: Value = serde_json::from_str(
        &std::fs::read_to_string(format!(
            "{}/../../html-frozen/{slug}/writer-cells.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
    .unwrap();
    let join = ["joins", "money_joins"]
        .iter()
        .flat_map(|list| cells[*list].as_array().into_iter().flatten())
        .find(|join| join["writer_key"] == writer_key)
        .unwrap_or_else(|| panic!("{slug} prints {writer_key}"));
    ["html_id", "peso_html_id", "cent_html_id"]
        .iter()
        .filter_map(|field| join[*field].as_str())
        .map(|cell| bir_print::frozen_html::printed_text(&html, cell))
        .collect::<Vec<_>>()
        .join(".")
        .replace([',', ' '], "")
}

/// The draft after `edits`, none of them refused.
fn taken(code: &str, draft: &Value, edits: Value) -> Value {
    let filled = fill(code, draft, edits.clone());
    assert_eq!(filled["rejected"], json!({}), "{code}: {edits}");
    filled
}

fn open_in(code: &str, year: i64, period: i64) -> Value {
    call_async(
        "screen_form_open",
        vec![TIN.into(), code.into(), year.into(), period.into()],
    )
    .unwrap_or_else(|error| panic!("{code} {year}/{period} opens: {error}"))
}

/// `draft` saved, opened again and filed: it still shows `shown` in each box,
/// which is what its official field files. Gives the amended copy of the
/// return once it is filed.
fn kept_filed_and_amended(
    code: &str,
    year: i64,
    period: i64,
    draft: &Value,
    shown: &[(&str, &str)],
) -> Value {
    let id = stored_id(&save(code, draft));
    let again = open_in(code, year, period);
    let filed = agent::field_map(kind_of(code).unwrap(), &again["draft"]).unwrap();
    for (key, text) in shown {
        assert_eq!(again["values"][key], *text, "{code} {key} opens again");
        assert_eq!(again["locks"][key], Value::Null, "{code} {key} is open");
        assert_eq!(filed[*key], *text, "{code} {key} is filed");
    }
    let sent = with_status(&serde_json::from_str(&raw_row(id).1).unwrap(), "Submitted");
    raw_exec(
        "UPDATE form_drafts SET status = 'Submitted', data_json = ?1 WHERE id = ?2",
        &[&serde_json::to_string(&sent).unwrap(), &id.to_string()],
    );
    let amended = call_async(
        "screen_form_amend",
        vec![TIN.into(), code.into(), year.into(), period.into()],
    )
    .unwrap_or_else(|error| panic!("{code} amendment opens: {error}"));
    assert_eq!(amended["draft"]["is_amended"], true, "{code}");
    amended
}

/// 1706 Schedule 4 item 1B: a lot with no building takes the higher of its two
/// values, so 6% of 1,500,000 is due where the price alone would give 60,000.
/// The filer may type a value of their own over it, which stands until a
/// value of Schedule 1 is typed again.
#[test]
fn the_fair_market_value_of_1706_is_worked_out_and_can_be_typed() {
    setup();
    const OWN: &str = "frm1706:txtFMVLI";
    let opened = open("1706", 1);
    assert_eq!(opened["locks"][OWN], Value::Null, "open from the start");
    let sale = taken(
        "1706",
        &opened["draft"],
        json!({
            "frm1706:j_id395:_1": "true",
            "frm1706:txtGross": "1000000",
            "frm1706:txtFMVLand": "1000000",
            "frm1706:txtFMVZonal": "1500000",
        }),
    );
    let shows = |filled: &Value, own: &str, due: &str| {
        assert_eq!(filled["values"][OWN], own);
        assert_eq!(filled["values"]["frm1706:txtRate"], due);
    };
    shows(&sale, "1,500,000.00", "90,000.00");
    // Several lots: each with its higher value, 1,700,000 in all.
    let typed = taken("1706", &sale["draft"], json!({ OWN: "1700000" }));
    shows(&typed, "1,700,000.00", "102,000.00");
    // Emptied, or a value of Schedule 1 typed again: worked out again.
    let emptied = taken("1706", &typed["draft"], json!({ OWN: "" }));
    shows(&emptied, "1,500,000.00", "90,000.00");
    let again = taken(
        "1706",
        &typed["draft"],
        json!({ "frm1706:txtFMVZonal": "1600000" }),
    );
    shows(&again, "1,600,000.00", "96,000.00");
    // Together in one step, the typed one stands.
    let together = taken(
        "1706",
        &opened["draft"],
        json!({
            "frm1706:txtFMVLand": "1000000",
            OWN: "1700000",
            "frm1706:txtFMVZonal": "1500000",
        }),
    );
    assert_eq!(together["values"][OWN], "1,700,000.00");
    // On a foreclosure sale the box is shut and Schedule 1's value stands.
    let foreclosed = taken(
        "1706",
        &typed["draft"],
        json!({ "frm1706:j_id395:_4": "true" }),
    );
    assert_eq!(foreclosed["values"][OWN], "1,500,000.00");
    assert!(foreclosed["relocks"][OWN].is_string(), "{foreclosed}");
    let refused = fill("1706", &foreclosed["draft"], json!({ OWN: "1700000" }));
    assert!(refused["rejected"][OWN].is_string(), "{refused}");
    assert_eq!(refused["draft"], foreclosed["draft"]);

    for key in [OWN, "derived:sched1_total"] {
        assert_eq!(
            on_paper("1706", "1706-2018", &typed["draft"], key),
            "1700000.00",
            "{key}"
        );
    }
    let year = typed["draft"]["taxable_year"].as_i64().unwrap_or(YEAR);
    let amended =
        kept_filed_and_amended("1706", year, 1, &typed["draft"], &[(OWN, "1,700,000.00")]);
    assert_eq!(amended["values"][OWN], "1,700,000.00");
}

/// 2550Q items 35 and 36: the output VAT on receivables not collected comes
/// off item 34, that on receivables collected later is added (item 37).
#[test]
fn items_35_and_36_of_2550q_are_typed_and_adjust_the_output_tax() {
    setup();
    let [less, add] = ["frm2550qv2024:lessOutputVat", "frm2550qv2024:addOutputVat"];
    let opened = open("2550Q", 1);
    for key in [less, add] {
        assert_eq!(opened["locks"][key], Value::Null, "{key} is open");
    }
    let sold = taken(
        "2550Q",
        &opened["draft"],
        json!({ "frm2550qv2024:vatableSales": "100000" }),
    );
    let adjusted = "frm2550qv2024:totalAdjOutput";
    assert_eq!(sold["values"][adjusted], "12,000.00");
    let typed = taken("2550Q", &sold["draft"], json!({ less: "2000", add: "500" }));
    assert_eq!(typed["values"][adjusted], "10,500.00");
    for (key, amount) in [(less, "2000.00"), (add, "500.00")] {
        assert_eq!(
            on_paper("2550Q", "2550q-2024", &typed["draft"], key),
            amount,
            "{key}"
        );
    }
    let amended = kept_filed_and_amended(
        "2550Q",
        YEAR,
        1,
        &typed["draft"],
        &[(less, "2,000.00"), (add, "500.00")],
    );
    assert_eq!(amended["values"][adjusted], "10,500.00");
}

/// The tax paid with the return an amended one replaces: typed on the amended
/// return only, it lowers what is still to pay, and an amended copy starts
/// without it.
#[test]
fn the_tax_already_paid_lowers_an_amended_1707_1707a_and_1702ex() {
    setup();
    for (code, period, slug, printed_key, edits, before, still_due) in [
        (
            "1707",
            1,
            "1707-2021",
            "frm1707:txtPg1P2I15TaxPaidInPrevRtrn",
            json!({
                "frm1707:rdoPg1I9TransDescCash": "true",
                "frm1707:txtPg2P4Sch2TaxBaseSellPrice1": "400000",
            }),
            60_000.0,
            "frm1707:txtPg1P2I16TaxPayable",
        ),
        (
            "1707A",
            0,
            "1707a-2021",
            "frm1707Av2021:txtI16BTotalTaxPaid",
            json!({ "frm1707Av2021:txtS1C3SellingPriceI1": "400000" }),
            60_000.0,
            "frm1707Av2021:txtI17TaxStillPayable",
        ),
        (
            "1702EX",
            0,
            "1702ex-2018",
            "derived:amount:txtPg2Pt4I47TaxPaidInReturnPrevFiled",
            json!({}),
            0.0,
            "frm1702EX:txtPg1Pt2I20TotalOverpmt",
        ),
    ] {
        let kind = kind_of(code).unwrap();
        let spec = bir_core::forms::agent::draft_locks::previous_payment::spec(kind).unwrap();
        let opened = open(code, period);
        let sold = taken(code, &opened["draft"], edits);
        assert_eq!(
            amount(&sold["values"], still_due),
            before,
            "{code}: {still_due}"
        );
        let paid = taken(
            code,
            &sold["draft"],
            json!({ spec.yes_key: "true", spec.key: "45000" }),
        );
        assert_eq!(paid["values"][spec.key], "45,000.00", "{code}");
        assert_eq!(
            amount(&paid["values"], still_due),
            before - 45_000.0,
            "{code}: {still_due}"
        );
        let paper = on_paper(code, slug, &paid["draft"], printed_key);
        assert!(paper.starts_with("45000"), "{code} prints {paper}");
        let amended = kept_filed_and_amended(
            code,
            YEAR,
            period,
            &paid["draft"],
            &[(spec.key, "45,000.00")],
        );
        assert_eq!(
            amended["locks"][spec.key],
            Value::Null,
            "{code}: open on the amended copy"
        );
    }
}

/// 2550M Schedule 4 up to December 2020: with sales to government in item 13A
/// both input tax amounts are typed. The government sales' share of the one
/// not directly attributable and the direct one, less the 7% standard input
/// tax, is item 20B.
#[test]
fn schedule_4_of_2550m_is_typed_up_to_2020_and_counts_in_item_20b() {
    setup();
    let [direct, shared] = ["txtinputtaxSched4", "txtInputTaxnotDirectSched4"];
    let needs = "Please enter a valid value on Item 13A to be able to load the Schedule 4.";
    let opened = open_in("2550M", 2020, 11);
    for key in [direct, shared] {
        assert_eq!(opened["locks"][key], Value::Null, "{key} is open");
    }
    // Typed before item 13A they are kept, and Check asks at item 13A.
    let asks_for_13a = |draft: &Value| {
        let asked = validated("2550M", draft)["errors"].clone();
        assert_eq!(asked[0]["message"], needs, "{asked}");
        assert_eq!(asked[0]["keys"][0], "frm2550m:txtTax13A");
    };
    let early = taken(
        "2550M",
        &opened["draft"],
        json!({ direct: "4000", shared: "1200" }),
    );
    for (key, amount) in [(direct, "4,000.00"), (shared, "1,200.00")] {
        assert_eq!(early["values"][key], amount, "{key}");
    }
    asks_for_13a(&early["draft"]);
    // 100,000.00 of 400,000.00 are the government's: a quarter of 1,200.00.
    let typed = taken(
        "2550M",
        &opened["draft"],
        json!({
            direct: "4000",
            shared: "1200",
            "frm2550m:txtTax13A": "100000",
            "frm2550m:txtTax14": "300000",
        }),
    );
    for (key, amount) in [
        (direct, "4,000.00"),
        (shared, "1,200.00"),
        ("txtTotalInputTaxnotDirectSched4", "300.00"),
        ("txtTotalInputSaletoGovernmentSched4", "4,300.00"),
        ("txtlessStdTaxSched4", "7,000.00"),
        ("frm2550m:txtTax20B", "-2,700.00"),
    ] {
        assert_eq!(typed["values"][key], amount, "{key}");
    }
    assert_eq!(validated("2550M", &typed["draft"])["errors"], json!([]));
    assert_eq!(
        on_paper("2550M", "2550m-2007", &typed["draft"], direct),
        "4000.00"
    );
    let amended = kept_filed_and_amended(
        "2550M",
        2020,
        11,
        &typed["draft"],
        &[(direct, "4,000.00"), (shared, "1,200.00")],
    );
    assert_eq!(amended["draft"]["schedule_4"], typed["draft"]["schedule_4"]);

    // Item 13A emptied: the amounts stay as well.
    let without = taken(
        "2550M",
        &typed["draft"],
        json!({ "frm2550m:txtTax13A": "0" }),
    );
    assert_eq!(without["draft"]["schedule_4"], typed["draft"]["schedule_4"]);
    asks_for_13a(&without["draft"]);
}

/// From January 2021 Schedule 4 is shut and says where the VAT the government
/// withheld goes. A return that already holds amounts there keeps them open.
#[test]
fn schedule_4_of_2550m_ended_with_2020() {
    setup();
    let [direct, shared] = ["txtinputtaxSched4", "txtInputTaxnotDirectSched4"];
    let ended = "Schedule 4 ended with December 2020. From January 2021, enter the VAT the government withheld in Schedule 8 (Item 23C).";
    let opened = open_in("2550M", 2021, 1);
    let sold = taken(
        "2550M",
        &opened["draft"],
        json!({ "frm2550m:txtTax13A": "100000" }),
    );
    for key in [direct, shared] {
        assert_eq!(opened["locks"][key], ended, "{key}");
        assert_eq!(opened["lock_notes"][key], ended, "{key}");
        let refused = fill("2550M", &sold["draft"], json!({ key: "4000" }));
        assert_eq!(refused["rejected"][key], ended, "{key}");
        assert_eq!(refused["draft"], sold["draft"], "{key}");
        let zero = fill("2550M", &sold["draft"], json!({ key: "0" }));
        assert_eq!(zero["rejected"], json!({}), "{key}: nothing to clear");
    }
    let mut held = sold["draft"].clone();
    held["schedule_4"] = json!({ "direct_input_tax": 4000.0, "not_direct_input_tax": 0.0 });
    let corrected = taken("2550M", &held, json!({ direct: "3000" }));
    assert_eq!(corrected["values"][direct], "3,000.00");
}

/// 1701A items 42 and 51, the "(add more...)" lines: the taxpayer's amount is
/// typed on the line as the spouse's is, and is row 1 of its table.
#[test]
fn the_other_income_lines_of_1701a_take_the_taxpayers_amount() {
    setup();
    for (atc, desc, own, total, paper) in [
        (
            "i_i012",
            "frm1701A:txt42Desc",
            "frm1701A:txt42A",
            "frm1701A:txt44A",
            "derived:amount_42A",
        ),
        (
            "i_i015",
            "frm1701A:txt51Desc",
            "frm1701A:txt51A",
            "frm1701A:txt52A",
            "derived:amount_51A",
        ),
    ] {
        let mut draft = open_any("1701A")["draft"].clone();
        draft["filer_type"] = json!("single_proprietor");
        draft["atc"] = json!(atc);
        let typed = taken("1701A", &draft, json!({ desc: "Rent", own: "500" }));
        assert_eq!(typed["values"][own], "500.00", "{own}");
        assert_eq!(amount(&typed["values"], total), 500.0, "{total}");
        let printed = on_paper("1701A", "1701a-2018", &typed["draft"], paper);
        assert!(printed.starts_with("500"), "{paper} prints {printed}");
        // The page empties the box with a zero (session.ts `fillOnce`).
        let cleared = taken("1701A", &typed["draft"], json!({ own: "0" }));
        assert_eq!(amount(&cleared["values"], total), 0.0, "{total}");
    }
}
