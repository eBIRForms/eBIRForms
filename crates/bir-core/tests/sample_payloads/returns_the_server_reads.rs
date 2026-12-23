//! The filing server refuses a return whose TIN, form or period is not its
//! file name's. It finds them by the exact field names below, so this test
//! reads the app's own returns the same way, for every form the app files.
//!
//! If it fails because a field, a form version or a file name changed: teach
//! the server the new one first, and let it know both until every released app
//! writes the new one. Then change the table here.

use bir_core::forms::queueable::{QueueableForm, QueueableKind};
use serde_json::Value;
use std::collections::BTreeMap;

use Part::{Always, Date, Day, Month, Quarter, ShortYear, Title, Year};

/// A piece of the period in a file name, and the field it is read from.
enum Part {
    /// The same on every return.
    Always(&'static str),
    /// Two digits.
    Month(&'static str),
    Day(&'static str),
    /// Four digits; a field with two (`25`) is of this century.
    Year(&'static str),
    /// The year's last two digits.
    ShortYear(&'static str),
    /// One `MM/DD/YYYY` field.
    Date(&'static str),
    /// `Q` and the number of the ticked box.
    Quarter(&'static [&'static str]),
    /// `_` and the title number, in capitals and without dashes.
    Title(&'static str),
}

/// What a file name adds after the period and no field holds.
enum Tail {
    None,
    /// `HHMMSS`, when the return was made.
    Clock,
    /// `WB` or `WF`.
    TaxType,
}

struct Form {
    /// The form type in its file names, with the version where there is one.
    form_type: &'static str,
    /// The TIN's three parts and the branch code.
    tin: [&'static str; 4],
    period: &'static [Part],
    /// The "Amended Return? Yes" box, on a form that has one.
    amended: Option<&'static str>,
    tail: Tail,
    /// A second field prefix the form's returns also use.
    also: Option<&'static str>,
}

const TIN: [&str; 4] = ["txtTIN1", "txtTIN2", "txtTIN3", "txtBranchCode"];
const PAGE_1_TIN: [&str; 4] = ["txtPg1TIN1", "txtPg1TIN2", "txtPg1TIN3", "txtPg1TIN4"];
const LETTERED_TIN: [&str; 4] = ["tinA", "tinB", "tinC", "branchCode"];

const fn form(
    form_type: &'static str,
    tin: [&'static str; 4],
    period: &'static [Part],
    amended: &'static str,
) -> Form {
    Form {
        form_type,
        tin,
        period,
        amended: Some(amended),
        tail: Tail::None,
        also: None,
    }
}

static FORMS: [Form; 43] = [
    Form {
        tail: Tail::Clock,
        amended: None,
        ..form(
            "0605",
            TIN,
            &[
                Month("txtReturnPeriodMonth"),
                Day("txtReturnPeriodDay"),
                Year("txtReturnPeriodYear"),
            ],
            "",
        )
    },
    form(
        "0619E",
        TIN,
        &[Month("txtMonth"), Year("txtYear")],
        "optAmend:Y",
    ),
    Form {
        tail: Tail::TaxType,
        also: None,
        ..form(
            "0619F",
            TIN,
            &[Month("txtMonth"), Year("txtYear")],
            "optAmend:Y",
        )
    },
    form(
        "1600PTv2018",
        PAGE_1_TIN,
        &[Month("txtPg1I1Month"), Year("txtPg1I1Year")],
        "rdoPg1I2AmendedYes",
    ),
    form(
        "1600VTv2018",
        PAGE_1_TIN,
        &[Month("txtPg1I1Month"), Year("txtPg1I1Year")],
        "rdoPg1I2AmendedYes",
    ),
    form(
        "1600WP",
        TIN,
        &[
            Month("DateWithholdingMonth"),
            Day("DateWithholdingDay"),
            Year("DateWithholdingYear"),
        ],
        "AmendedReturn_1",
    ),
    form(
        "1601Cv2018",
        TIN,
        &[Month("txtMonth"), Year("txtYear")],
        "AmendedRtn_1",
    ),
    form(
        "1601EQ",
        TIN,
        &[
            Year("txtYear"),
            Quarter(&[
                "optQuarter:1",
                "optQuarter:2",
                "optQuarter:3",
                "optQuarter:4",
            ]),
        ],
        "optAmend:Y",
    ),
    form(
        "1601FQ",
        TIN,
        &[
            Year("txtYear"),
            Quarter(&["OptQuarter1", "OptQuarter2", "OptQuarter3", "OptQuarter4"]),
        ],
        "AmendedRtn_1",
    ),
    form(
        "1602Qv2018",
        TIN,
        &[
            Year("txtYear"),
            Quarter(&["qtr_1", "qtr_2", "qtr_3", "qtr_4"]),
        ],
        "AmendedRtn1",
    ),
    form(
        "1603Qv2018",
        TIN,
        &[
            Year("txtYear"),
            Quarter(&["optQuarter1", "optQuarter2", "optQuarter3", "optQuarter4"]),
        ],
        "AmendedRtn_1",
    ),
    form("1604C", LETTERED_TIN, &[Year("txtYear")], "amendedRtn_1"),
    form("1604Ev2018", TIN, &[Year("txtYear")], "AmendedRtn_1"),
    form("1604F", LETTERED_TIN, &[Year("txtYear")], "amendedRtn_1"),
    form(
        "1606",
        TIN,
        &[
            Month("txtDateMonth"),
            Day("txtDateDay"),
            Year("txtDateYear"),
            Title("txtTCT"),
        ],
        "j_id217:_1",
    ),
    form(
        "1700v2018",
        [
            "txtPg1I4TIN1",
            "txtPg1I4TIN2",
            "txtPg1I4TIN3",
            "txtPg1I4BranchCode",
        ],
        &[Year("txtPg1I1Year")],
        "rdoPg1I2AmendedYes",
    ),
    form(
        "1701v2018",
        [
            "txtPg1I4TIN1",
            "txtPg1I4TIN2",
            "txtPg1I4TIN3",
            "txtPg1I4BranchCode",
        ],
        &[Always("12"), Year("txtPg1I1Year")],
        "rdoPg1I2AmendedYes",
    ),
    form(
        "1701A",
        TIN,
        &[Month("txtMonth"), Year("txtYear")],
        "optAmendedReturn_1",
    ),
    form(
        "1701MS",
        ["txtPg1TIN1", "txtPg1TIN2", "txtPg1TIN3", "txtPg1BranchCode"],
        &[Month("txtMonthNo1"), Year("txtYearNo1")],
        "txtAmendedYesNo2",
    ),
    form(
        "1701Qv2018",
        TIN,
        &[
            Year("txtYear"),
            Quarter(&["DateQuarter_1", "DateQuarter_2", "DateQuarter_3"]),
        ],
        "AmendedRtn_1",
    ),
    form(
        "1702EXv2018C",
        [
            "txtPg1Pt1I6TINC1",
            "txtPg1Pt1I6TINC2",
            "txtPg1Pt1I6TINC3",
            "txtPg1Pt1I6TINC4",
        ],
        &[Month("ddlPg1I2Date"), Year("txtPg1I2YearEnd")],
        "rdoPg1I3AmendedYes",
    ),
    form(
        "1702MXv2018C",
        [
            "txtPg1Pt1I6TINC1",
            "txtPg1Pt1I6TINC2",
            "txtPg1Pt1I6TINC3",
            "txtPg1Pt1I6TINC4",
        ],
        &[Month("ddlPg1I2Date"), ShortYear("txtPg1I2YearEnd")],
        "rdoPg1I3AmendedYes",
    ),
    form(
        "1702Qv2018C",
        TIN,
        &[
            Year("txtYrEndYear"),
            Quarter(&["rbQuarter_1", "rbQuarter_2", "rbQuarter_3"]),
        ],
        "rbAmendedRtn_1",
    ),
    form(
        "1702RTv2018C",
        [
            "txtPg1Pt1I6TIN1",
            "txtPg1Pt1I6TIN2",
            "txtPg1Pt1I6TIN3",
            "txtPg1Pt1I6TIN4",
        ],
        &[Month("ddlPg1I2Month"), Year("txtPg1I2Year")],
        "rdoPg1I3AmmendYes",
    ),
    form(
        "1706",
        TIN,
        &[
            Month("txtDateMonth"),
            Day("txtDateDay"),
            Year("txtDateYear"),
            Title("txtTCT"),
        ],
        "j_id217:_1",
    ),
    form(
        "1707v2021",
        PAGE_1_TIN,
        &[
            Month("txtPg1I1Month"),
            Day("txtPg1I1Day"),
            Year("txtPg1I1Year"),
        ],
        "rdoPg1I2AmendedYes",
    ),
    Form {
        tail: Tail::None,
        also: Some("frm1707"),
        ..form(
            "1707Av2021",
            ["txtI5TIN1", "txtI5TIN2", "txtI5TIN3", "txtI5BranchMask"],
            &[
                Month("txtI1YearEndMonth"),
                Day("txtI1YearEndDay"),
                Year("txtI1YearEndYear"),
            ],
            "rdoI2AmemdedYes",
        )
    },
    form(
        "1800v2018",
        TIN,
        &[Month("txtMonth"), Day("txtDate"), Year("txtYear")],
        "AmendedRtn_1",
    ),
    form(
        "1801v2018",
        ["tinA_1", "tinB_1", "tinC_1", "branchCode_1"],
        &[
            Month("txtDateMonth"),
            Day("txtDateDay"),
            Year("txtDateYear"),
        ],
        "amendedRtn_1",
    ),
    form(
        "2000v2018",
        TIN,
        &[Month("txtMonth"), Year("txtYear")],
        "AmendedRtn_1",
    ),
    form(
        "2000OTv2018",
        TIN,
        &[Date("txtTransactionDate")],
        "AmendedRtn_1",
    ),
    form(
        "2200Av2020",
        LETTERED_TIN,
        &[
            Month("txtDateMonth"),
            Day("txtDateDay"),
            Year("txtDateYear"),
        ],
        "amendedRtn_1",
    ),
    form(
        "2200ANv2018",
        TIN,
        &[Month("txtMonth"), Day("txtDate"), Year("txtYear")],
        "AmendedRtn1",
    ),
    form(
        "2200Cv2018",
        PAGE_1_TIN,
        &[
            Month("txtPg1I1Month"),
            Day("txtPg1I1Day"),
            Year("txtPg1I1Year"),
        ],
        "rdoPg1I2AmendedYes",
    ),
    form(
        "2200Mv2018",
        PAGE_1_TIN,
        &[
            Month("txtPg1I1Month"),
            Day("txtPg1I1Day"),
            Year("txtPg1I1Year"),
        ],
        "rdoPg1I2AmendedYes",
    ),
    form(
        "2200Pv2020",
        PAGE_1_TIN,
        &[
            Month("txtPg1I1Month"),
            Day("txtPg1I1Day"),
            Year("txtPg1I1Year"),
        ],
        "rdoPg1I2AmendedYes",
    ),
    Form {
        tail: Tail::Clock,
        also: None,
        ..form(
            "2200S",
            TIN,
            &[Month("txtMonth1"), Day("txtDate"), Year("txtForYr")],
            "amendedRtn_1",
        )
    },
    form(
        "2200Tv2020",
        LETTERED_TIN,
        &[
            Month("txtDateMonth"),
            Day("txtDateDay"),
            Year("txtDateYear"),
        ],
        "amendedRtn_1",
    ),
    form(
        "2550M",
        TIN,
        &[Month("RtnYear"), Year("txtYear")],
        "OptAmendedYN1",
    ),
    form(
        "2550Qv2024",
        ["txtTIN1", "txtTIN2", "txtTIN3", "branchCode"],
        &[
            Month("selectedMonthNo2"),
            Year("txtYearNo2"),
            Quarter(&["OptQuarter1", "OptQuarter2", "OptQuarter3", "OptQuarter4"]),
        ],
        "amendedReturnYesNo5",
    ),
    form(
        "2551Qv2018",
        TIN,
        &[
            Month("rtnMonth"),
            Year("txtYear"),
            Quarter(&["qtr_1", "qtr_2", "qtr_3", "qtr_4"]),
        ],
        "amendedRtn_1",
    ),
    form(
        "2552v2018",
        PAGE_1_TIN,
        &[
            Month("txtPg1I1Month"),
            Day("txtPg1I1Day"),
            Year("txtPg1I1Year"),
        ],
        "rdoPg1I2AmendedYes",
    ),
    form(
        "2553",
        TIN,
        &[
            Month("itemYearEndMonth"),
            Year("txtYearEnded"),
            Quarter(&["optQtr:_1", "optQtr:_2", "optQtr:_3", "optQtr:_4"]),
        ],
        "optAmended_1",
    ),
];

type Fields = Vec<(String, String)>;

fn fields(xml: &str) -> Fields {
    xml.split("<div>")
        .skip(1)
        .filter_map(|chunk| {
            let (key, rest) = chunk.split("</div>").next()?.split_once('=')?;
            // A few fields have no form before their name. They are not part of this check.
            key.split_once(':')?;
            let value = rest.strip_suffix(&format!("{key}=")).unwrap_or(rest);
            Some((key.to_owned(), value.trim().to_owned()))
        })
        .collect()
}

/// The one value of the field `name`; empty where the return has none.
fn value<'a>(fields: &'a Fields, name: &str) -> Result<&'a str, String> {
    let mut found = fields
        .iter()
        .filter(|(key, _)| {
            key.split_once(':')
                .is_some_and(|(_, field)| field.eq_ignore_ascii_case(name))
        })
        .map(|(_, value)| value.as_str());
    let first = found.next().unwrap_or("");
    match found.find(|other| *other != first) {
        Some(other) => Err(format!("{name} is there twice: {first}, {other}")),
        None => Ok(first),
    }
}

fn two(fields: &Fields, name: &str) -> Result<String, String> {
    let text = value(fields, name)?;
    if !matches!(text.len(), 1 | 2) || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("no month or day in {name}: {text:?}"));
    }
    Ok(format!("{text:0>2}"))
}

fn year(fields: &Fields, name: &str) -> Result<String, String> {
    let text = value(fields, name)?;
    match text.len() {
        _ if !text.bytes().all(|byte| byte.is_ascii_digit()) => {}
        4 => return Ok(text.to_owned()),
        2 => return Ok(format!("20{text}")),
        _ => {}
    }
    Err(format!("no year in {name}: {text:?}"))
}

fn period(form: &Form, fields: &Fields) -> Result<String, String> {
    let mut period = String::new();
    for part in form.period {
        period += &match part {
            Always(text) => (*text).to_owned(),
            Month(name) | Day(name) => two(fields, name)?,
            Year(name) => year(fields, name)?,
            ShortYear(name) => year(fields, name)?[2..].to_owned(),
            Date(name) => {
                let date = value(fields, name)?;
                let digits = date.replace('/', "");
                if date.len() != 10 || digits.len() != 8 {
                    return Err(format!("no date in {name}: {date:?}"));
                }
                digits
            }
            Quarter(boxes) => {
                let mut ticked = Vec::new();
                for (number, name) in (1..).zip(*boxes) {
                    if value(fields, name)? == "true" {
                        ticked.push(number);
                    }
                }
                match ticked[..] {
                    [quarter] => format!("Q{quarter}"),
                    _ => return Err(format!("ticked quarters: {ticked:?}")),
                }
            }
            Title(name) => {
                let title = value(fields, name)?.replace('-', "").to_ascii_uppercase();
                if !(1..=20).contains(&title.len())
                    || !title.bytes().all(|byte| byte.is_ascii_alphanumeric())
                {
                    return Err(format!(
                        "{name} is not 1 to 20 letters or digits: {title:?}"
                    ));
                }
                format!("_{title}")
            }
        };
    }
    Ok(period)
}

/// The return names the TIN, form and period of its file name
/// (`{TIN}-{form}-{period}#…#.xml`).
fn read(file_name: &str, fields: &Fields) -> Result<(), String> {
    let named = file_name.split('#').next().unwrap_or("");
    let mut parts = named.splitn(3, '-');
    let (Some(tin), Some(form_type), Some(named)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err(format!("not a file name: {file_name}"));
    };
    let form = FORMS
        .iter()
        .find(|form| form.form_type == form_type)
        .ok_or_else(|| format!("the server does not know the form type {form_type}"))?;

    let own = format!("frm{form_type}");
    let plain = own.split('v').next().unwrap_or(&own);
    for (key, _) in fields {
        let prefix = key.split(':').next().unwrap_or("");
        if ![Some(own.as_str()), Some(plain), form.also]
            .into_iter()
            .flatten()
            .any(|known| known.eq_ignore_ascii_case(prefix))
        {
            return Err(format!("the prefix of {key} is not the form's"));
        }
    }

    let [first, second, third, branch] = form.tin;
    let branch = value(fields, branch)?;
    let zeros = if branch.len() == 3 { "00" } else { "" };
    let spelled = format!(
        "{}{}{}{zeros}{branch}",
        value(fields, first)?,
        value(fields, second)?,
        value(fields, third)?
    );
    if spelled != tin {
        return Err(format!("the TIN fields {:?} spell {spelled:?}", form.tin));
    }

    let period = period(form, fields)?;
    let rest = named
        .strip_prefix(&period)
        .ok_or_else(|| format!("the fields spell the period {period}"))?;
    let rest = match form.tail {
        Tail::None => Some(rest),
        Tail::Clock => rest.get(6..),
        Tail::TaxType => rest.strip_prefix("WB").or_else(|| rest.strip_prefix("WF")),
    }
    .ok_or_else(|| format!("the name ends {rest:?} after {period}"))?;
    // Nothing follows: an amended return keeps the name of the first one.
    if !rest.is_empty() {
        return Err(format!("the name has {rest:?} after the period {period}"));
    }
    Ok(())
}

/// One return: its file name, what was changed in the sample, its fields.
struct Made {
    code: String,
    label: String,
    name: String,
    amended: bool,
    fields: Fields,
}

fn make<F: QueueableForm>(
    label: &str,
    value: Value,
    changed: bool,
    amended: bool,
    out: &mut Vec<Made>,
) {
    // A change this form cannot hold (a month its draft refuses) is no return.
    let Ok(mut draft) = serde_json::from_value::<F>(value) else {
        return;
    };
    draft.compute();
    if amended && !draft.mark_amended() {
        return;
    }
    // What is filed. A changed sample may miss a rule of the form (a year that
    // is not its period's); its fields are written all the same, and where the
    // form writes none, it is left out. The samples themselves all count.
    let xml = draft.official_payload().or_else(|refused| {
        let layout = draft.official_layout().expect("the form's layout");
        bir_core::official_xml::write(&layout, &draft.field_map())
            .map_err(|error| format!("{error}; {refused:?}"))
    });
    let xml = match xml {
        Ok(xml) => xml,
        Err(error) => {
            assert!(changed, "{} {label}: {error}", F::FORM_CODE);
            return;
        }
    };
    out.push(Made {
        code: F::FORM_CODE.to_owned(),
        label: label.to_owned(),
        name: draft.submission_filename(),
        amended,
        fields: fields(&xml),
    });
}

type Change = Box<dyn Fn(&mut Value)>;

/// The sample, and the sample for other months, quarters, years and titles.
fn changes(code: &str, seed: &Value) -> Vec<(String, Change)> {
    let mut out: Vec<(String, Change)> = vec![("sample".into(), Box::new(|_| ()))];
    for key in [
        "month",
        "year_end_month",
        "period_end_month",
        "quarter",
        "transaction_month",
        "donation_month",
        "death_month",
    ] {
        if !seed.get(key).is_some_and(Value::is_number) {
            continue;
        }
        let last = match (key, code) {
            ("quarter", "1701Q" | "1702Q") => 3,
            ("quarter", _) => 4,
            _ => 12,
        };
        for number in 1..=last {
            out.push((
                format!("{key}={number}"),
                Box::new(move |value| {
                    value[key] = number.into();
                    if value.get("tax_period_basis").is_some() {
                        let calendar = value["year_end_month"] == 12;
                        value["tax_period_basis"] =
                            if calendar { "calendar" } else { "fiscal" }.into();
                    }
                    if value.get("is_short_period").is_some() {
                        value["is_short_period"] = (number != 12).into();
                    }
                }),
            ));
        }
    }
    if seed["quarter"] == "First" {
        for quarter in ["Second", "Third", "Fourth"] {
            out.push((
                format!("quarter={quarter}"),
                Box::new(move |value| value["quarter"] = quarter.into()),
            ));
        }
    }
    for key in [
        "taxable_year",
        "year",
        "transaction_year",
        "donation_year",
        "death_year",
        "year_end_year",
    ] {
        if seed.get(key).is_some_and(Value::is_number) {
            out.push((
                format!("{key}=2024"),
                Box::new(move |value| value[key] = 2024.into()),
            ));
        }
    }
    if seed.get("tct_number").is_some() {
        for title in ["T-1234567890", "abcdefghij1234567890", "2025Q1", "T-0001V1"] {
            out.push((
                format!("title={title}"),
                Box::new(move |value| value["tct_number"] = title.into()),
            ));
        }
    }
    match code {
        "0605" => out.push((
            "period=08/31/2024".into(),
            Box::new(|value| {
                value["return_period"] = serde_json::json!({"month": 8, "day": 31, "year": 2024});
            }),
        )),
        "0619F" => out.push((
            "tax_type=WB".into(),
            Box::new(|value| value["tax_type"] = "WB".into()),
        )),
        "2000OT" => out.push((
            "date=12/01/2024".into(),
            Box::new(|value| value["transaction_date"] = "12/01/2024".into()),
        )),
        _ => {}
    }
    out
}

/// The two forms with a draft of their own beside the others.
fn make_1601c_and_2551q(out: &mut Vec<Made>) {
    use bir_core::forms::form_2551q::{Item13Election, TaxPeriodBasis};
    let mut put = |code: &str,
                   tin: &str,
                   form_type: &str,
                   period: String,
                   email: &str,
                   amended: bool,
                   xml: String| {
        let tin = bir_core::naming::Tin::parse_digits(tin).expect("TIN");
        out.push(Made {
            code: code.to_owned(),
            label: period.clone(),
            name: bir_core::naming::iaf_filename(&tin, form_type, &period, email),
            amended,
            fields: fields(&xml),
        });
    };
    for (month, year, amended) in [(6, 2025, false), (12, 2024, false), (1, 2026, true)] {
        let mut draft = super::form_1601c::sample_1601c();
        draft.month = month;
        draft.taxable_year = year;
        draft.is_amended = amended;
        draft.compute();
        let xml = draft.try_to_bir_xml_payload().expect("a 1601C return");
        put(
            "1601C",
            &draft.tin,
            "1601Cv2018",
            draft.period_code(),
            &draft.email_address,
            amended,
            xml,
        );
    }
    for (end, year, quarter, amended) in [
        (12, 2025, 1, false),
        (6, 2025, 3, false),
        (3, 2024, 4, true),
        (12, 2024, 2, false),
    ] {
        let mut draft = super::form_2551q::sample_2551q();
        draft.year_end_month = end;
        draft.taxable_year = year;
        draft.quarter = quarter;
        draft.is_amended = amended;
        draft.tax_period_basis = if end == 12 {
            TaxPeriodBasis::Calendar
        } else {
            TaxPeriodBasis::Fiscal
        };
        if quarter != 1 {
            draft.item_13_election = Item13Election::NotApplicable;
        }
        draft.recompute(None);
        let xml = draft.to_bir_xml_payload().expect("a 2551Q return");
        put(
            "2551Q",
            &draft.tin,
            "2551Qv2018",
            draft.period_code(),
            &draft.email,
            amended,
            xml,
        );
    }
}

/// Returns of every form the app files, for several periods, some amended.
fn made() -> Vec<Made> {
    let mut out = Vec::new();
    for (name, seeds) in super::agent_seeds() {
        let code = name.to_ascii_uppercase();
        let Some(kind) = QueueableKind::from_form_code(&code) else {
            continue;
        };
        if bir_core::with_queueable_kind!(kind, F => F::NEVER_FILED) {
            continue;
        }
        for (index, seed) in seeds.iter().enumerate() {
            for (label, change) in changes(&code, seed) {
                let changed = label != "sample";
                for amended in [false, true] {
                    if changed && (index > 0 || amended) {
                        continue;
                    }
                    let mut value = seed.clone();
                    change(&mut value);
                    let label = format!("sample {index}, {label}, amended {amended}");
                    bir_core::with_queueable_kind!(kind, F => make::<F>(&label, value, changed, amended, &mut out));
                }
            }
        }
    }
    make_1601c_and_2551q(&mut out);
    out
}

#[test]
fn every_filed_return_names_itself_in_the_fields_the_server_reads() {
    let made = made();
    let wrong: Vec<String> = made
        .iter()
        .filter_map(|made| {
            let why = read(&made.name, &made.fields).err()?;
            Some(format!(
                "{} ({}): {}: {why}",
                made.code, made.label, made.name
            ))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "the filing server would refuse these returns (see the top of {}):\n{}",
        file!(),
        wrong.join("\n")
    );

    for form in &FORMS {
        let mut amended = made
            .iter()
            .filter(|made| made.amended && made.name.split('-').nth(1) == Some(form.form_type));
        let ticked = amended.next().map(|made| {
            let name = form
                .amended
                .unwrap_or_else(|| panic!("{} can be amended", form.form_type));
            value(&made.fields, name)
        });
        assert_eq!(
            ticked,
            form.amended.map(|_| Ok("true")),
            "{}: the box of an amended return is {:?}",
            form.form_type,
            form.amended
        );
    }

    let mut counted: BTreeMap<&str, usize> = BTreeMap::new();
    for made in &made {
        let form_type = made.name.split('-').nth(1).expect("form type");
        *counted.entry(form_type).or_default() += 1;
    }
    for form in &FORMS {
        let returns = counted.get(form.form_type).copied().unwrap_or(0);
        assert!(returns >= 3, "{}: {returns} returns read", form.form_type);
    }
    assert_eq!(counted.len(), FORMS.len());
}

#[test]
fn a_field_under_another_name_is_noticed_on_every_form() {
    let made = made();
    for form in &FORMS {
        let sample = made
            .iter()
            .find(|made| made.name.split('-').nth(1) == Some(form.form_type))
            .unwrap_or_else(|| panic!("no return of {}", form.form_type));
        let mut read_fields: Vec<&str> = form.tin.to_vec();
        for part in form.period {
            match part {
                Always(_) => {}
                Month(name) | Day(name) | Year(name) | ShortYear(name) | Date(name)
                | Title(name) => read_fields.push(name),
                Quarter(boxes) => read_fields.extend(
                    boxes
                        .iter()
                        .filter(|name| value(&sample.fields, name) == Ok("true")),
                ),
            }
        }
        for name in read_fields {
            let mut renamed = sample.fields.clone();
            for (key, _) in &mut renamed {
                if key
                    .split_once(':')
                    .is_some_and(|(_, field)| field.eq_ignore_ascii_case(name))
                {
                    key.push_str("New");
                }
            }
            assert!(
                read(&sample.name, &renamed).is_err(),
                "{}: {name} is not read",
                form.form_type
            );
        }
    }
}

/// A title number the server does not take in a file name is refused by the
/// form's own check, on the box, before anything is sent.
#[test]
fn a_title_number_the_server_refuses_is_refused_by_the_form() {
    fn refused<F: QueueableForm>(value: Value) -> bool {
        let mut draft = serde_json::from_value::<F>(value).expect("a draft");
        draft.compute();
        draft
            .validate()
            .iter()
            .any(|(field, _)| field == "tct_number")
    }
    let mut forms = 0;
    for (name, seeds) in super::agent_seeds() {
        if seeds[0].get("tct_number").is_none() {
            continue;
        }
        forms += 1;
        let kind = QueueableKind::from_form_code(&name.to_ascii_uppercase()).expect("a kind");
        for (title, takes) in [
            ("ABCDEFGHIJ1234567890", true),
            ("ABCDEFGHIJ12345678901", false),
            ("7", true),
            ("", false),
            ("-", false),
            ("--------------------", false),
            ("T 123", false),
            ("T/123", false),
            ("T_123", false),
        ] {
            let mut value = seeds[0].clone();
            value["tct_number"] = title.into();
            let refused = bir_core::with_queueable_kind!(kind, F => refused::<F>(value));
            assert_eq!(refused, !takes, "{name}: title {title:?}");
        }
    }
    assert_eq!(forms, 2, "1606 and 1706 name a title");
}
