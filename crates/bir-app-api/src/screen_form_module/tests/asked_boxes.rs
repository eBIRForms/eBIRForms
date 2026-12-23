//! A box the check asks for takes typing on the page, whatever was chosen
//! before.
//!
//! Each form opens blank and every message is answered as a filer would.
//! Then each choice and each amount the page takes is tried on its own, and
//! what the check asks next is answered too. A form fails when a message is
//! left standing with every box of it shut, with one of them shut while
//! nothing typed in the others takes it away, or with none of them keeping
//! what is typed; and when a box the page leaves open is refused in words
//! that give the filer nothing to do.
//!
//! What is typed only has to lead on; whether it is right is for other
//! tests. The host is asked, for one taxpayer and one period a form; what
//! the screen makes of its answers is for the page's own tests. A profile
//! box behind Edit counts as open. Not tried: a choice or an amount a second
//! time, so no two of them in another order; a text, a number or a date that
//! nothing asks for, but all at once on the first page and beside a chosen
//! row; a table's rows after its first; the third and later entries of a
//! list of places, district offices, months or years; and pages more than
//! five choices away from the blank one.
use super::*;
use std::collections::VecDeque;

/// Messages whose `keys` name no box, or a box of another item: the boxes
/// each asks for, by its form and a part of "field: message".
const MEANS: &[(&str, &str, &[&str])] = &[
    (
        "0605",
        "other manner of payment",
        &["frm0605:txtOthersName"],
    ),
    (
        "1600WP",
        "Please fill up Part II",
        &["frm1600WP:txtAtcCode1"],
    ),
    (
        "0619F",
        "Please fill up Part II",
        &[
            "frm0619F:txtTaxTypeCode",
            "frm0619F:txtTax13",
            "frm0619F:txtTax14",
        ],
    ),
    (
        "1601C",
        "Schedule I row 1 requires month",
        &["frm1601c:sched1:txtMonthYear0"],
    ),
    (
        "1601C",
        "Schedule I row 1 requires a valid MM/DD/YYYY date paid",
        &["frm1601c:sched1:txtDatePaid0"],
    ),
    (
        "1601C",
        "Schedule I row 1 requires a drawee bank",
        &["frm1601c:sched1:txtBankCode0"],
    ),
    (
        "1601C",
        "Schedule I row 1 requires a payment reference",
        &["frm1601c:sched1:txtNumber0"],
    ),
    ("1601EQ", "value for tax base", &["frm1601EQ:txtTaxBase1"]),
    ("1601FQ", "value for tax base", &["frm1601FQ:txtTaxBase1"]),
    (
        "1701",
        "needs Part X and its attachments",
        &[
            "frm1701:rdoPg1I19IncomeExemptNo",
            "frm1701:rdoPg1I20IncomeSpecialNo",
        ],
    ),
    (
        "1701",
        "Mark whether Schedule 1 row is",
        &[
            "frm1701:chkPg2IShed1a_1Taxpayer",
            "frm1701:chkPg2IShed1a_1Spouse",
        ],
    ),
    // With more special tax than tax due, Item 22 is below zero: the way out
    // is Part VI Item 3.
    (
        "1701",
        "page 1 Item 25A",
        &["frm1701:txtPg1I25A", "frm1701:txtPg4ISc6_3A"],
    ),
    (
        "1701",
        "Part IX Item 11 must be equal to Item 23 on Page 2 Part V Schedule 3.A (Taxpayer",
        &["frm1701:txtPg4IPart9_1A", "frm1701:txtPg4IPart9_2A"],
    ),
    (
        "1701",
        "Part IX Item 11 must be equal to Item 23 on Page 2 Part V Schedule 3.A (Spouse",
        &["frm1701:txtPg4IPart9_1B", "frm1701:txtPg4IPart9_2B"],
    ),
    (
        "1701",
        "Schedule 5 Item #1",
        &["frm1701:txtPg3IShed5_1Desc", "frm1701:txtPg3IShed5_1Legal"],
    ),
    (
        "1701",
        "Schedule 5 Item #2",
        &["frm1701:txtPg3IShed5_2Desc", "frm1701:txtPg3IShed5_2Legal"],
    ),
    (
        "1701",
        "Schedule 5 Item #4",
        &["frm1701:txtPg3IShed5_4Desc", "frm1701:txtPg3IShed5_4Legal"],
    ),
    (
        "1701",
        "Schedule 5 Item #5",
        &["frm1701:txtPg3IShed5_5Desc", "frm1701:txtPg3IShed5_5Legal"],
    ),
    (
        "1701",
        "Sum of Column B, C and D",
        &["frm1701:txtPg3IShed6_4A", "frm1701:txtPg3IShed6_4B"],
    ),
    (
        "1701",
        "invalid TIN format for Spouse",
        &[
            "frm1701:txtPg2I1TIN1",
            "frm1701:txtPg2I1TIN2",
            "frm1701:txtPg2I1TIN3",
            "frm1701:txtPg2I1BranchCode",
        ],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 3.",
        &["frm1701:rdoPg2I3SpouseTypeS", "frm1701:rdoPg2I3SpouseTypeP"],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 4.",
        &["frm1701:rdoPg2I4ATC_II012", "frm1701:rdoPg2I4ATC_II015"],
    ),
    (
        "1701",
        "Spouse Item 4 ATC is not available",
        &[
            "frm1701:rdoPg2I3SpouseTypeS",
            "frm1701:rdoPg2I3SpouseTypeP",
            "frm1701:rdoPg2I3SpouseTypeC",
            "frm1701:rdoPg2I4ATC_II012",
        ],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 5.",
        &["frm1701:txtPg2I5SpouseName"],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 6.",
        &["frm1701:txtPg2I6TelNum"],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 7.",
        &["frm1701:txtPg2I7Citizenship"],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 8.",
        &[
            "frm1701:rdoPg2I8ForeignTaxCreditsYes",
            "frm1701:rdoPg2I8ForeignTaxCreditsNo",
        ],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 9.",
        &["frm1701:txtPg2I9ForeignTaxNumber"],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 10.",
        &[
            "frm1701:rdoPg2I10IncomeExemptYes",
            "frm1701:rdoPg2I10IncomeExemptNo",
        ],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 11.",
        &[
            "frm1701:rdoPg2I11IncomeSpecialYes",
            "frm1701:rdoPg2I11IncomeSpecialNo",
        ],
    ),
    (
        "1701",
        "Spouse on Page 2 Part IV Item 12A.",
        &[
            "frm1701:rdoPg2I12AMethodDeductionI",
            "frm1701:rdoPg2I12AMethodDeductionO",
        ],
    ),
    ("1701Q", "item_52_taxpayer:", &["frm1701q:txt52A"]),
    ("1701Q", "item_52_spouse:", &["frm1701q:txt52B"]),
    (
        "1701Q",
        "option for Item 25.",
        &["frm1701q:optSpouseTaxRate_1", "frm1701q:optSpouseTaxRate_2"],
    ),
    (
        "1702EX",
        "Item 39 should be equal to Page 3 Schedule 3 Item 10",
        &["frm1702EX:txtPg3Pt6S3I1NetIncomePerBook"],
    ),
    (
        "1702EX",
        "Page 2 Part 4 Item 48",
        &["frm1702EX:txtPg2Pt4I48OtherTaxCrPmtDesc"],
    ),
    (
        "1702EX",
        "Page 3 Part 6 Item 17",
        &["frm1702EX:txtPg3Pt6I17OthersDDesc"],
    ),
    (
        "1702MX",
        "Month cannot be equal to December",
        &["frm1702MX:ddlPg1I2Date"],
    ),
    (
        "1702MX",
        "Page 3 Schedule 6 Item 1.",
        &[
            "frm1702MX:txtPg6Sc6I1description",
            "frm1702MX:txtPg6Sc6I1legal",
        ],
    ),
    (
        "1702MX",
        "Page 3 Schedule 6 Item 4.",
        &[
            "frm1702MX:txtPg3Sc6I4description",
            "frm1702MX:txtPg3Sc6I4legal",
        ],
    ),
    (
        "1702MX",
        "Page 4 Schedule 7 Item 4.",
        &["frm1702MX:txtPg3IShed7_4Year"],
    ),
    (
        "1702MX",
        "Page 4 Schedule 7 Item 5.",
        &["frm1702MX:txtPg3IShed7_5Year"],
    ),
    (
        "1702MX",
        "Page 4 Schedule 7 Item 6.",
        &["frm1702MX:txtPg3IShed7_6Year"],
    ),
    (
        "1702MX",
        "Page 4 Schedule 8.1 Item 4.",
        &["frm1702MX:txtPg3IShed8_4Year"],
    ),
    (
        "1702MX",
        "Page 4 Schedule 8.1 Item 5.",
        &["frm1702MX:txtPg3IShed8_5Year"],
    ),
    (
        "1702MX",
        "Page 4 Schedule 8.1 Item 6.",
        &["frm1702MX:txtPg3IShed8_6Year"],
    ),
    (
        "1702MX",
        "Page 4 Schedule 10 Item 2.",
        &["frm1702MX:txtPg4Sc10Itm2"],
    ),
    (
        "1702MX",
        "Page 4 Schedule 10 Item 5.",
        &["frm1702MX:txtPg4Sc10Itm5"],
    ),
    (
        "1702MX",
        "Page 4 Schedule 10 Item 7.",
        &["frm1702MX:txtPg4Sc10Itm7"],
    ),
    (
        "1702RT",
        "Schedule V Item 10 must be equal Item 39",
        &["frm1702RT:txtPg4Sc5I1NetIncome"],
    ),
    (
        "2000OT",
        "Item 17 tax due is zero",
        &["frm2000OT:Sched2:txtGrossSellingPrice"],
    ),
    (
        "2200M",
        "Page 1 Item 11 (Place of Removal)",
        &[
            "frm2200M:txtPg1Pt1I11Region",
            "frm2200M:txtPg1Pt1I11Province",
            "frm2200M:txtPg1Pt1I11City",
        ],
    ),
    (
        "2200P",
        "Page 1 Item 11 (Place of Removal)",
        &[
            "frm2200P:txtPg1Pt1I11Region",
            "frm2200P:txtPg1Pt1I11Province",
            "frm2200P:txtPg1Pt1I11City",
        ],
    ),
    (
        "2550Q",
        "schedule_1[0]: Empty fields are not allowed",
        &[
            "txtDatePurchase10",
            "txtSourceCode10",
            "txtDescription10",
            "txtEstimatedLife10",
            "txtRecognizedLife10",
        ],
    ),
    (
        "2550Q",
        "Only dates on or before December 31, 2021",
        &["txtDatePurchase10"],
    ),
    (
        "2550Q",
        "schedule_4[0]: Empty fields are not allowed",
        &[
            "txtDate40",
            "txtDate4To0",
            "txtNameOfMiller40",
            "txtNameOfTaxpayer40",
            "txtOfficialReceiptNumber40",
        ],
    ),
];

/// Parts of such a refusal: the app's own words for a box it cannot write.
const NOTHING_TO_DO: [&str; 3] = [
    "draft has no",
    "cannot be filled",
    "computed by BIR's own formulas",
];

/// The boxes of `refused`, all open on their page, that are refused that way.
fn without_a_way(refused: &Map<String, Value>) -> Vec<String> {
    refused
        .iter()
        .map(|(key, why)| format!("{key} is open | {why}"))
        .filter(|said| NOTHING_TO_DO.iter().any(|words| said.contains(words)))
        .collect()
}

pub(super) type Edits = Vec<(String, String)>;

/// One box of the page, from its schema entry.
#[derive(Clone, Default)]
pub(super) struct Drawn {
    pub(super) key: String,
    pub(super) kind: String,
    /// Its item's number and name with its own, to know a ZIP code by.
    label: String,
    choices: Vec<String>,
    max: usize,
    /// It takes whole pesos.
    whole: bool,
    /// The boxes of its one-answer group.
    pub(super) group: Vec<String>,
    /// The month, day and year boxes it is one date or period with.
    date: Vec<String>,
    computed: bool,
    /// Its table, and the row there.
    pub(super) row: Option<(usize, usize)>,
}

impl Drawn {
    pub(super) fn is_choice(&self) -> bool {
        matches!(self.kind.as_str(), "sel" | "radio" | "chk")
    }

    fn is_first_row(&self) -> bool {
        self.row.is_none_or(|(_, row)| row == 0)
    }

    /// The choices its list offers on `page`: the host's, else the
    /// schema's, without the entry that means none ("00", "(Select…)").
    pub(super) fn listed(&self, page: &Page) -> Vec<String> {
        let mut listed: Vec<String> = page.options[&self.key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| o["value"].as_str().map(str::to_string))
            .collect();
        if listed.is_empty() {
            listed.clone_from(&self.choices);
        }
        listed.retain(|v| !v.is_empty() && v != "-" && !v.starts_with("(Select"));
        listed.retain(|v| v.len() < 2 || !v.chars().all(|c| c == '0'));
        listed
    }

    /// What a filer could type here, in the order to try.
    pub(super) fn samples(&self, page: &Page) -> Vec<String> {
        let key = self.key.to_lowercase();
        let label = self.label.to_lowercase();
        let is = |word: &str| key.contains(word) || label.contains(word);
        let words = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match self.kind.as_str() {
            "sel" => {
                let mut listed = self.listed(page);
                listed.truncate(3);
                listed
            }
            "radio" | "chk" => words(&["true"]),
            "date" => vec![
                format!("01/15/{YEAR}"),
                format!("01/15/{}", YEAR - 1),
                format!("06/15/{YEAR}"),
                format!("01/15/{}", YEAR - 5),
            ],
            "money" if self.whole => words(&["1000", "1"]),
            "money" => words(&["1000.00", "1.00"]),
            _ if is("branch") => words(&["00000", "000", "001", "00001"]),
            // One of the three groups of a TIN, by the box's own number.
            _ if is("tin") && (1..=5).contains(&self.max) => {
                match key
                    .rsplit("tin")
                    .next()
                    .and_then(|rest| rest.chars().find(char::is_ascii_digit))
                {
                    Some('2') => words(&["456"]),
                    Some('3') => words(&["788"]),
                    _ => words(&["123"]),
                }
            }
            _ if is("tin") => words(&["12345678800000", "123456788000", "123456788"]),
            _ if is("email") => words(&["juan@example.com"]),
            _ if is("rdo") => words(&["040", "044"]),
            _ if is("psic") => words(&["0111", "01111"]),
            _ if is("zip") => words(&["1000"]),
            _ if is("telephone") || is("contact") || is("telnum") => words(&["0281234567"]),
            _ if is("month") => words(&["01", "1", "January"]),
            _ if is("year") => vec![YEAR.to_string(), (YEAR % 100).to_string()],
            _ if is("day") => words(&["15"]),
            // Domestic or importation, on 2550Q.
            _ if is("sourcecode") => words(&["D"]),
            "int" | "num" | "pct" => words(&["5", "1", "1000"]),
            _ => {
                let mut texts = words(&["SAMPLE", "SAMPLE TEXT", "5"]);
                if self.max > 0 {
                    texts.iter_mut().for_each(|text| text.truncate(self.max));
                }
                texts
            }
        }
    }

    /// Ticks it, or puts `value` in it, as the page writes that: the others
    /// of its one-answer group are unticked with it.
    pub(super) fn put(&self, value: &str) -> Edits {
        let others = self
            .group
            .iter()
            .filter(|other| value == "true" && **other != self.key)
            .map(|other| (other.clone(), "false".to_string()));
        others
            .chain([(self.key.clone(), value.to_string())])
            .collect()
    }
}

/// The boxes of a form's page, in its order.
pub(super) fn drawn_boxes(code: &str) -> Vec<Drawn> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let texts =
        |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().map(text).collect() };
    let flag = |v: &Value| v.as_bool() == Some(true) || v.as_u64() == Some(1);
    let one = |f: &Value, label: String| Drawn {
        kind: text(&f["t"]),
        label,
        max: f["m"].as_u64().unwrap_or(0) as usize,
        whole: flag(&f["w"]),
        computed: flag(&f["c"]),
        choices: f["o"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| match o {
                Value::String(o) if o.starts_with('"') => None,
                Value::String(o) => Some(match o.split_once(" - ") {
                    Some((code, _)) if !code.contains(' ') => code.to_string(),
                    _ => o.clone(),
                }),
                other => other["value"].as_str().map(str::to_string),
            })
            .collect(),
        ..Drawn::default()
    };
    let mut boxes: Vec<Drawn> = Vec::new();
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut group_of: Vec<Option<String>> = Vec::new();
    let form = schema_entry(code).unwrap();
    for (table, item) in form["parts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
        .enumerate()
    {
        let dates: Vec<Vec<String>> = ["one_dates", "one_periods"]
            .iter()
            .flat_map(|name| item[*name].as_array().into_iter().flatten())
            .map(texts)
            .collect();
        for f in item["f"].as_array().into_iter().flatten() {
            let key = text(&f["k"]);
            let group = Some(text(&f["grp"])).filter(|group| !group.is_empty());
            if let Some(group) = &group {
                groups.entry(group.clone()).or_default().push(key.clone());
            }
            group_of.push(group);
            let label = [&item["no"], &item["l"], &f["l"]].map(text).join(" ");
            boxes.push(Drawn {
                date: dates
                    .iter()
                    .find(|date| date.contains(&key))
                    .cloned()
                    .unwrap_or_default(),
                key,
                ..one(f, label)
            });
        }
        for (row, keys) in item["keys"].as_array().into_iter().flatten().enumerate() {
            for (col, key) in item["cols"].as_array().unwrap().iter().zip(texts(keys)) {
                group_of.push(None);
                boxes.push(Drawn {
                    key,
                    row: Some((table, row)),
                    ..one(col, text(&col["l"]))
                });
            }
        }
    }
    for (b, group) in boxes.iter_mut().zip(group_of) {
        if let Some(group) = group {
            b.group.clone_from(&groups[&group]);
        }
    }
    boxes
}

/// The page of a return as it stands.
#[derive(Clone)]
pub(super) struct Page {
    pub(super) draft: Value,
    pub(super) locks: Value,
    options: Value,
    pub(super) values: Value,
    /// The boxes another answer keeps shut, as of the last check.
    off: Value,
    /// The choices that led here.
    path: Vec<String>,
}

impl Page {
    /// The page `screen_form_open` answered.
    pub(super) fn of(opened: &Value) -> Page {
        Page {
            draft: opened["draft"].clone(),
            locks: opened["locks"].clone(),
            options: opened["options"].clone(),
            values: opened["values"].clone(),
            off: json!({}),
            path: Vec::new(),
        }
    }

    fn holds(&self, key: &str) -> bool {
        let shown = self.values[key].as_str().unwrap_or("").trim();
        !matches!(shown, "" | "false" | "0" | "00" | "000" | "0.00" | "-")
    }

    /// What the check says of the page, and the boxes another answer keeps shut.
    pub(super) fn checked(&self, code: &str) -> (Value, Map<String, Value>) {
        // Check as `screen_form_validate` does, but for the print it lays out to
        // name the attached pages: here that would take most of the time.
        let kind = kind_of(code).unwrap();
        let mut draft = self.draft.clone();
        take_amendment_mark(&mut draft);
        on_large_stack(move || {
            let (values, errors, _) =
                evaluate_here(kind, &mut draft, &BTreeSet::new()).expect("the check runs");
            (errors, conditions::off_boxes(kind, &draft, &values))
        })
        .unwrap()
    }

    /// The page after `edits`, and the boxes that refused theirs.
    pub(super) fn after(
        &self,
        code: &str,
        edits: &[(String, String)],
    ) -> (Page, Map<String, Value>) {
        let edits: Map<String, Value> = edits.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        let filled = fill(code, &self.draft, Value::Object(edits));
        let mut locks = self.locks.clone();
        for (key, lock) in filled["relocks"].as_object().into_iter().flatten() {
            locks[key] = lock.clone();
        }
        let refused = filled["rejected"].as_object().cloned().unwrap_or_default();
        let page = Page {
            draft: filled["draft"].clone(),
            locks,
            options: filled["options"].clone(),
            values: filled["values"].clone(),
            off: self.off.clone(),
            path: self.path.clone(),
        };
        (page, refused)
    }
}

struct Sweep {
    code: &'static str,
    boxes: BTreeMap<String, Drawn>,
    /// Their keys, in the page's order.
    order: Vec<String>,
    /// Profile boxes the page opens with Edit.
    editable: BTreeSet<String>,
    /// What the check asked so far, with the boxes that were open for it.
    seen: BTreeSet<String>,
    /// The entries of `MEANS` the check said.
    said: BTreeSet<&'static str>,
    dead_ends: BTreeSet<String>,
}

impl Sweep {
    /// Whether the page takes no typing in the box.
    fn is_shut(&self, page: &Page, key: &str) -> bool {
        self.boxes
            .get(key)
            .is_none_or(|b| b.computed || b.kind == "hidden")
            || page.locks[key].is_string() && !self.editable.contains(key)
            || page.off[key].is_string()
    }

    /// What the check asks on `page`: each message with its boxes.
    fn asked(&mut self, page: &mut Page) -> Vec<(String, Vec<String>)> {
        let (errors, off) = page.checked(self.code);
        page.off = Value::Object(off);
        let mut asked = Vec::new();
        for error in errors.as_array().unwrap() {
            let message = error["message"].as_str().unwrap().to_string();
            let said = format!("{}: {message}", error["field"].as_str().unwrap());
            let meant = MEANS
                .iter()
                .find(|(form, part, _)| *form == self.code && said.contains(part));
            let keys = match meant {
                Some((_, part, boxes)) => {
                    self.said.insert(*part);
                    boxes.iter().map(|key| key.to_string()).collect()
                }
                None => error["keys"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|key| key.as_str().map(str::to_string))
                    .collect(),
            };
            asked.push((message, keys));
        }
        asked
    }

    /// The edits of the `n`th thing to type in the box: its whole date, or the
    /// `n`th open answer of its group.
    fn typed(&self, page: &Page, b: &Drawn, n: usize) -> Option<Edits> {
        if !b.date.is_empty() {
            let (month, day, year) = [(1, 15, YEAR), (6, 15, YEAR - 1), (12, 31, YEAR)][..]
                .get(n)
                .copied()?;
            let last = b.date.len() - 1;
            return Some(
                b.date
                    .iter()
                    .enumerate()
                    .map(|(i, key)| {
                        let part = &self.boxes[key];
                        let number = if i == 0 {
                            month
                        } else if i == last {
                            year
                        } else {
                            day
                        };
                        let short = if i == last && part.max == 2 {
                            number % 100
                        } else {
                            number
                        };
                        let from_list = part.listed(page).into_iter().find(|v| {
                            v.parse::<i64>()
                                .is_ok_and(|v| v == number || v == number % 100)
                        });
                        (key.clone(), from_list.unwrap_or(format!("{short:02}")))
                    })
                    .collect(),
            );
        }
        if !b.group.is_empty() {
            let mut open = b.group.iter().filter(|key| !self.is_shut(page, key));
            return open.nth(n).map(|key| self.boxes[key].put("true"));
        }
        b.samples(page).get(n).map(|value| b.put(value))
    }

    /// The page after `edits`, all to boxes it leaves open, and the boxes that
    /// refused theirs; notes those refused with nothing to do.
    fn enter(&mut self, page: &Page, edits: &[(String, String)]) -> (Page, Map<String, Value>) {
        let (next, refused) = page.after(self.code, edits);
        self.dead_ends.extend(without_a_way(&refused));
        (next, refused)
    }

    /// Answers what the check asks until it asks nothing more that can be
    /// typed, and notes the messages left with a shut box or with nothing
    /// kept. With `only_new`, only as long as the page asks something it had
    /// not asked before.
    fn answer(&mut self, mut page: Page, only_new: bool) -> Page {
        let mut tries: BTreeMap<String, usize> = BTreeMap::new();
        let mut first_said = BTreeSet::new();
        loop {
            let asked = self.asked(&mut page);
            let mut new = !only_new;
            for (message, keys) in &asked {
                let open: Vec<&String> = keys.iter().filter(|k| !self.is_shut(&page, k)).collect();
                let said = format!("{message} {open:?}");
                if self.seen.insert(said.clone()) {
                    first_said.insert(said.clone());
                }
                new |= first_said.contains(&said) || open.is_empty();
            }
            if !new {
                return page;
            }
            let mut edits = Edits::new();
            let mut left = BTreeSet::new();
            for (message, keys) in &asked {
                let (shut, open): (Vec<&String>, Vec<&String>) =
                    keys.iter().partition(|key| self.is_shut(&page, key));
                let open: Vec<&Drawn> = open.into_iter().map(|key| &self.boxes[key]).collect();
                let held =
                    |b: &Drawn| page.holds(&b.key) || b.group.iter().any(|key| page.holds(key));
                let kept = open.iter().any(|b| held(b));
                // One row at a time, a date or a group once, blank boxes first.
                let row = open.iter().filter_map(|b| b.row).min();
                let mut once = BTreeSet::new();
                let mut next: Vec<&Drawn> = open
                    .into_iter()
                    .filter(|b| b.row.is_none() || b.row == row)
                    .filter(|b| once.insert(b.group.first().or(b.date.first()).unwrap_or(&b.key)))
                    .filter(|b| {
                        let n = tries.get(&b.key).copied().unwrap_or(0);
                        self.typed(&page, b, n).is_some()
                    })
                    .collect();
                if next.iter().any(|b| !held(b)) {
                    next.retain(|b| !held(b));
                }
                if next.is_empty() && (!shut.is_empty() || !kept) {
                    left.insert(format!(
                        "{message} | boxes {keys:?} | shut {shut:?} | after {:?}",
                        page.path
                    ));
                }
                for b in next {
                    if !edits.iter().any(|(key, _)| *key == b.key) {
                        let n = tries.entry(b.key.clone()).or_insert(0);
                        edits.extend(self.typed(&page, b, *n).unwrap());
                        *n += 1;
                    }
                }
            }
            if edits.is_empty() {
                self.dead_ends.extend(left);
                return page;
            }
            page = self.enter(&page, &edits).0;
        }
    }

    /// What can be chosen or typed next on `page`, by name, with its box: a
    /// list's choices, an answer, and an amount large enough to matter.
    fn offers(&self, page: &Page) -> Vec<(String, String, Edits)> {
        let of_box = |b: &Drawn| {
            let named =
                |value: String| (format!("{}={value}", b.key), b.key.clone(), b.put(&value));
            self.offered(page, b)
                .into_iter()
                .map(named)
                .collect::<Vec<_>>()
        };
        self.order
            .iter()
            .flat_map(|key| of_box(&self.boxes[key]))
            .collect()
    }

    fn offered(&self, page: &Page, b: &Drawn) -> Vec<String> {
        if !b.is_first_row()
            || !b.date.is_empty()
            || self.is_shut(page, &b.key)
            || self.editable.contains(&b.key)
        {
            return Vec::new();
        }
        let key = b.key.to_lowercase();
        match b.kind.as_str() {
            "sel" => {
                let mut listed = b.listed(page);
                let long = [
                    "rdo", "prov", "city", "brgy", "municip", "country", "month", "day", "year",
                ];
                if long.iter().any(|word| key.contains(word)) {
                    listed.truncate(2);
                }
                listed
            }
            "radio" | "chk" => vec!["true".to_string()],
            "money" if b.whole => vec!["900000".to_string()],
            "money" => vec!["900000.00".to_string()],
            _ => Vec::new(),
        }
    }

    /// First samples for the boxes among `those` that are open and blank.
    fn rest(&self, page: &Page, those: impl Fn(&Drawn) -> bool) -> Edits {
        self.boxes
            .values()
            .filter(|b| those(b) && !b.is_choice())
            .filter(|b| !page.holds(&b.key) && !self.is_shut(page, &b.key))
            .filter_map(|b| Some((b.key.clone(), b.samples(page).first()?.clone())))
            .collect()
    }
}

fn sweep(code: &'static str) {
    setup();
    let period = page_period_of(code);
    // A yearly return of a year that is over.
    let year = if period == 0 { YEAR - 1 } else { YEAR };
    let opened = call_async(
        "screen_form_open",
        vec![TIN.into(), code.into(), year.into(), period.into()],
    )
    .unwrap();
    let boxes = drawn_boxes(code);
    let mut sweep = Sweep {
        code,
        order: boxes.iter().map(|b| b.key.clone()).collect(),
        boxes: boxes.into_iter().map(|b| (b.key.clone(), b)).collect(),
        editable: serde_json::from_value(opened["profile_edit"].clone()).unwrap_or_default(),
        seen: BTreeSet::new(),
        said: BTreeSet::new(),
        dead_ends: BTreeSet::new(),
    };
    let first = sweep.answer(Page::of(&opened), false);
    // Everything it leaves open, typed at once.
    let rest = sweep.rest(&first, |_| true);
    sweep.enter(&first, &rest);
    let mut tried: BTreeSet<String> = BTreeSet::new();
    let mut pages = VecDeque::from([(first, BTreeSet::new())]);
    // Each page with what the page before it refused.
    while let Some((page, refused_before)) = pages.pop_front() {
        let mut offers = sweep.offers(&page);
        offers.retain(|(name, ..)| !tried.contains(name));
        let again: Edits = offers
            .iter()
            .filter(|(name, ..)| refused_before.contains(name))
            .flat_map(|(.., edits)| edits.clone())
            .collect();
        let mut refused = BTreeSet::new();
        if !again.is_empty() {
            let still = sweep.enter(&page, &again).1;
            offers.retain(|(name, key, _)| {
                let not_yet = refused_before.contains(name) && still.contains_key(key);
                if not_yet {
                    refused.insert(name.clone());
                }
                !not_yet
            });
        }
        let mut led_to = Vec::new();
        for (name, key, edits) in offers {
            let (mut next, not_taken) = sweep.enter(&page, &edits);
            if not_taken.contains_key(&key) {
                refused.insert(name);
                continue;
            }
            next.path.push(name.clone());
            tried.insert(name);
            let b = &sweep.boxes[&key];
            if b.is_choice() {
                let rest = sweep.rest(&next, |cell| b.row.is_some() && cell.row == b.row);
                if !rest.is_empty() {
                    next = sweep.enter(&next, &rest).0;
                }
            }
            led_to.push(sweep.answer(next, true));
        }
        led_to.retain(|next| next.path.len() < 5);
        pages.extend(led_to.into_iter().map(|next| (next, refused.clone())));
    }
    assert!(
        tried.iter().any(|name| name.contains("=900000")),
        "{code}: no amount was typed"
    );
    let dead_ends: Vec<String> = sweep.dead_ends.into_iter().collect();
    assert!(dead_ends.is_empty(), "{code}\n{}", dead_ends.join("\n"));
    for (_, part, _) in MEANS.iter().filter(|(form, ..)| *form == code) {
        assert!(
            sweep.said.contains(part),
            "{code} does not say {part:?}: take it out of MEANS"
        );
    }
}

macro_rules! forms {
    ($($name:ident $code:literal)*) => {
        $(#[test]
        fn $name() {
            sweep($code);
        })*

        const SWEPT: &[&str] = &[$($code),*];
    };
}

forms! {
    form_0605 "0605"
    form_0619e "0619E"
    form_0619f "0619F"
    form_1600pt "1600PT"
    form_1600vt "1600VT"
    form_1600wp "1600WP"
    form_1601c "1601C"
    form_1601eq "1601EQ"
    form_1601fq "1601FQ"
    form_1602q "1602Q"
    form_1603q "1603Q"
    form_1604c "1604C"
    form_1604e "1604E"
    form_1604f "1604F"
    form_1606 "1606"
    form_1700 "1700"
    form_1701 "1701"
    form_1701a "1701A"
    form_1701ms "1701MS"
    form_1701q "1701Q"
    form_1702ex "1702EX"
    form_1702mx "1702MX"
    form_1702q "1702Q"
    form_1702rt "1702RT"
    form_1706 "1706"
    form_1707 "1707"
    form_1707a "1707A"
    form_1800 "1800"
    form_1801 "1801"
    form_2000 "2000"
    form_2000ot "2000OT"
    form_2200a "2200A"
    form_2200an "2200AN"
    form_2200c "2200C"
    form_2200m "2200M"
    form_2200p "2200P"
    form_2200s "2200S"
    form_2200t "2200T"
    form_2307 "2307"
    form_2550m "2550M"
    form_2550q "2550Q"
    form_2551q "2551Q"
    form_2552 "2552"
    form_2553 "2553"
}

#[test]
fn every_form_is_swept() {
    let forms: BTreeSet<&str> = AgentFormKind::all()
        .into_iter()
        .map(|kind| kind.form_code())
        .collect();
    assert_eq!(SWEPT.iter().copied().collect::<BTreeSet<_>>(), forms);
    assert_eq!(SWEPT.len(), forms.len());
}
