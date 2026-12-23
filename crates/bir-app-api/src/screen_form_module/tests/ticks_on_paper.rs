//! Every tick of a page stands on the paper, in its own box.
//!
//! On all 44 forms each check box, and each answer of a question that takes
//! one, is set as a press on the page sets it: on the returns of the samples,
//! on a new return, and on the return that has what the answer asks for first.
//! Every return this gives is printed and compared with its page: the box of a
//! tick has an X where the page shows the tick, and is empty where it shows
//! none. A tick whose box the sheet keeps under another key must bring an X
//! that no other answer of its question brings.
//!
//! The ticks left out are the ones the form's sheet names with a reason
//! (`not_joined`: BIR's paper has no box for them) and [`WITHOUT_X`].

use super::whole_texts_on_paper::{OPENED_TOGETHER, Page, reasons, squeezed, with_every_row};
use super::*;

/// Ticks that never have an X: the form, the tick and why.
const WITHOUT_X: &[(&str, &str, &str)] = &[
    (
        "1600WP",
        "frm1600WP:SpecialLaw_1",
        "the form always files No for item 11",
    ),
    (
        "2551Q",
        "frm2551Qv2018:taxRateNA",
        "the page's answer for a filer the question is not for: both boxes stay empty",
    ),
];

/// What the page asks for before it takes an answer, beside
/// [`radio_untick::seed`]: the form, the start of the answer's key and the
/// boxes to fill, one after the other.
const ASKED_FIRST: &[(&str, &str, &[(&str, &str)])] = &[
    (
        "1701MS",
        "frm1701MS:txtToBe",
        &[("frm1701MS:txtPriorYearsNo1a", "5000")],
    ),
    (
        "1701Q",
        "frm1701q:optSpouseMethod",
        &[
            ("frm1701q:optType_1", "true"),
            (rows_income_q::CIVIL_STATUS, "Married"),
            ("frm1701q:optSpouseType_1", "true"),
            ("frm1701q:optSpouseATC_1", "true"),
        ],
    ),
    (
        "2552",
        "frm2552:rdoPg1Overpayment",
        &[("frm2552:txtPg1P2I18CredTaxWthhld", "5000")],
    ),
    (
        "2553",
        "frm2553:ifoverpay",
        &[("frm2553:txt14C", "1000"), ("frm2553:txt20B", "5000")],
    ),
];

/// A place with an X: the printed page, the box, its input and its part.
type Mark = (usize, String, Option<String>, Option<u32>);

/// The X's of a printed return and the texts of its boxes.
#[derive(Default)]
pub(super) struct Paper {
    marks: BTreeSet<Mark>,
    /// Whether the box with this key has an X.
    pub(super) boxes: BTreeMap<String, bool>,
    /// What the box with this key holds, in capitals and without spaces.
    pub(super) held: BTreeMap<String, String>,
}

impl Paper {
    pub(super) fn of(kind: AgentFormKind, printed: &bir_sheet::FilledSheet) -> Self {
        let parts = printed.papers.iter().flat_map(|paper| {
            (paper.pages.iter().map(|page| &page.cells))
                .chain(paper.strips.iter().map(|strip| &strip.cells))
        });
        let mut paper = Self::default();
        for (at, cells) in parts.enumerate() {
            for cell in cells {
                let key = &cell.cell.writer_key;
                let text: String = cell.runs.iter().map(|run| run.text.text.as_str()).collect();
                (paper.held.entry(key.clone()).or_default()).push_str(&squeezed(&text));
                // An X in a row of letter boxes is a letter.
                if !cell.cell.comb_slots.is_empty() {
                    continue;
                }
                let ticked = cell.runs.iter().filter(|run| run.text.text == "X");
                let marks: Vec<Mark> = ticked
                    .map(|run| {
                        let id = cell.cell.id.clone();
                        (at, id, run.input_id.clone(), run.slot_index)
                    })
                    .collect();
                *paper.boxes.entry(key.clone()).or_default() |= !marks.is_empty();
                paper.marks.extend(marks);
            }
        }
        // Two boxes in one cell: the sheet names each by its own input.
        let slug = crate::bir_module::print_slug_for(kind.form_code()).expect("a sheet");
        let sheet = bir_sheet::embedded_sheet(slug).expect("a sheet");
        for join in &sheet.writer_cells.xbox_joins {
            let own = |(_, cell, input, _): &Mark| {
                let mut ids = join.html_ids.iter();
                ids.any(|id| id == cell || Some(id) == input.as_ref())
            };
            let ticked = paper.marks.iter().any(own);
            let key = join.writer_key.clone();
            paper.boxes.entry(key).or_insert(ticked);
        }
        paper
    }
}

fn paper(page: &Page) -> Paper {
    Paper::of(page.kind, &page.printed())
}

/// The question of a tick that is in no group of answers: its own, or whose
/// employer a row of 1700 names, the Taxpayer's or the Spouse's.
pub(super) fn asked_with(key: &str) -> &str {
    let row = key.strip_suffix(['T', 'S']);
    row.filter(|row| row.starts_with("frm1700:") && row.ends_with("PartVIEmployee"))
        .unwrap_or(key)
}

pub(super) fn is_ticked(page: &Page, key: &str) -> bool {
    matches!(page.values[key].as_str(), Some("true" | "1" | "Y"))
}

/// What the page sends for a press on `answer`: its tick, and the question's
/// other answers without theirs.
pub(super) fn pressed(question: &[&str], answer: Option<&str>) -> Map<String, Value> {
    (question.iter())
        .map(|one| {
            let tick = if answer == Some(*one) {
                "true"
            } else {
                "false"
            };
            (one.to_string(), json!(tick))
        })
        .collect()
}

/// The ticks of a form and what became of them.
struct Ticks<'a> {
    kind: AgentFormKind,
    open: BTreeSet<String>,
    /// The answers of each question; a check box is a question of its own.
    questions: Vec<Vec<&'a str>>,
    /// The ticks that are left out, for a reason.
    without_box: BTreeSet<&'a str>,
    /// The ticks that had their X.
    shown: BTreeSet<&'a str>,
    /// What the page last said of a tick it does not take.
    refused: BTreeMap<&'a str, String>,
    faults: BTreeSet<String>,
}

impl<'a> Ticks<'a> {
    fn waits(&self, answer: &str) -> bool {
        !self.shown.contains(answer) && !self.without_box.contains(answer)
    }

    /// The questions with an answer that had no X so far.
    fn waiting(&self) -> Vec<Vec<&'a str>> {
        let waits = |question: &&Vec<&'a str>| question.iter().any(|one| self.waits(one));
        self.questions.iter().filter(waits).cloned().collect()
    }

    fn fault(&mut self, key: &str, page: &str, why: &str) {
        let code = self.kind.form_code();
        self.faults.insert(format!("{code} {key}, {page}: {why}"));
    }

    /// Prints a return and compares the boxes of all its ticks with the page.
    fn print(&mut self, page: &Page, name: &str) -> Paper {
        let paper = paper(page);
        for key in self.questions.concat() {
            match (is_ticked(page, key), paper.boxes.get(key)) {
                (true, Some(true)) => {
                    self.shown.insert(key);
                }
                (true, Some(false)) => self.fault(key, name, "ticked on the page only"),
                (false, Some(true)) => self.fault(key, name, "ticked on the paper only"),
                (false, Some(false)) | (_, None) => {}
            }
        }
        paper
    }

    /// Sets the answers of `question` on `page`, each on a return of its own.
    fn ask(&mut self, page: &Page, name: &str, question: &[&'a str]) {
        let shut = page.shut();
        let mut papers = Vec::new();
        for &answer in question {
            let after = match shut.get(answer) {
                Some(why) => Err(why.to_string()),
                None => page
                    .with(&pressed(question, Some(answer)), &self.open)
                    .and_then(|(after, refused)| match refused.get(answer) {
                        Some(why) => Err(why.to_string()),
                        None if is_ticked(&after, answer) => Ok(after),
                        None => Err(format!("the page shows {}", after.values[answer])),
                    }),
            };
            match after {
                Ok(after) => {
                    let paper = self.print(&after, &format!("{name}, {answer}"));
                    papers.push((answer, paper));
                }
                Err(why) => {
                    self.refused.insert(answer, why);
                }
            }
        }
        // A tick whose box has another key: its X's against the ones the other answers bring, and none.
        let named = |(answer, paper): &(&'a str, Paper)| {
            paper.boxes.contains_key(*answer) || self.without_box.contains(answer)
        };
        if papers.iter().all(named) {
            return;
        }
        let mut others: Vec<BTreeSet<Mark>> = Vec::new();
        if let Ok((none, _)) = page.with(&pressed(question, None), &self.open)
            && question.iter().all(|one| !is_ticked(&none, one))
        {
            others.push(paper(&none).marks);
        }
        for (at, one) in papers.iter().enumerate() {
            if named(one) {
                continue;
            }
            let (answer, own) = (one.0, &one.1);
            let beside = (papers.iter().enumerate())
                .filter(|(other, _)| *other != at)
                .map(|(_, (_, paper))| &paper.marks);
            let beside: Vec<_> = others.iter().chain(beside).collect();
            if beside.is_empty() {
                self.refused
                    .insert(answer, String::from("no other answer beside it"));
            } else if beside.iter().all(|marks| **marks != own.marks)
                && beside.iter().any(|marks| !own.marks.is_subset(marks))
            {
                self.shown.insert(answer);
            } else {
                let code = self.kind.form_code();
                self.faults
                    .insert(format!("{code} {answer}, {name}: no X of its own"));
            }
        }
    }

    fn ask_all(&mut self, page: &Page, name: &str) {
        for question in self.waiting() {
            self.ask(page, name, &question);
        }
    }

    /// `page` with these boxes filled, one after the other.
    fn filled<'b>(&self, page: Page, boxes: impl IntoIterator<Item = (&'b str, &'b str)>) -> Page {
        boxes.into_iter().fold(page, |page, (key, value)| {
            let edit = Map::from_iter([(key.to_string(), json!(value))]);
            page.with(&edit, &self.open).expect("the page").0
        })
    }
}

fn new_return(kind: AgentFormKind, period: i64) -> Option<Page> {
    let code = kind.form_code();
    let asked = vec![TIN.into(), code.into(), YEAR.into(), period.into()];
    let opened = call_async("screen_form_open", asked).ok()?;
    Some(Page::of(kind, &opened["draft"]))
}

/// Sets every tick of a form; `shown` are the boxes of its page.
fn set_every_tick(ticks: &mut Ticks, shown: &BTreeMap<String, Value>) {
    let (kind, code) = (ticks.kind, ticks.kind.form_code());
    let samples = print_key_sources::sample_drafts(code);
    let mut pages: Vec<Page> = samples.iter().map(|draft| Page::of(kind, draft)).collect();
    pages.extend(new_return(kind, page_period_of(code)));
    for (at, page) in pages.iter().enumerate() {
        ticks.print(page, &format!("return {at}"));
    }
    for (at, page) in pages.iter().enumerate() {
        ticks.ask_all(page, &format!("return {at}"));
    }
    // The quarter follows the period the return is opened for.
    for period in 2..=4 {
        if !ticks.waiting().is_empty()
            && let Some(page) = new_return(kind, period)
        {
            ticks.print(&page, &format!("period {period}"));
        }
    }
    // What an answer asks for first.
    let new = pages.pop().expect("a return");
    for question in ticks.waiting() {
        for &answer in &question {
            if !ticks.waits(answer) {
                continue;
            }
            let (_, first) = radio_untick::seed(code, answer);
            let named = (ASKED_FIRST.iter())
                .filter(|(form, start, _)| *form == code && answer.starts_with(start))
                .flat_map(|(_, _, boxes)| boxes.iter().copied());
            let mut page = ticks.filled(new.clone(), named);
            for edits in &first {
                let edits = edits.as_object().expect("edits");
                page = page.with(edits, &ticks.open).expect("the page").0;
            }
            ticks.ask(&page, "with what it asks for", &question);
        }
    }
    for (_, answers) in OPENED_TOGETHER.iter().filter(|(form, _)| *form == code) {
        let page = ticks.filled(new.clone(), answers.iter().copied());
        ticks.ask_all(&page, "with its answers");
        let page = with_every_row(&page, shown, &ticks.open);
        ticks.ask_all(&page, "with its answers and every row");
    }
    // The answers of the page from its top to its foot: each may open others.
    let mut fields: Vec<(&String, &Value)> = shown.iter().collect();
    fields.sort_by_key(|(_, field)| field["place"].as_u64());
    let offered = (fields.iter())
        .filter(|(_, field)| matches!(field["t"].as_str(), Some("chk" | "radio" | "sel")))
        .flat_map(|(key, field)| {
            let trials = print_key_sources::trials(field, "").into_iter().take(8);
            trials.map(move |answer| Map::from_iter([((*key).clone(), json!(answer))]))
        });
    let mut page = new;
    let mut shut = page.shut();
    for edit in offered {
        let waiting = ticks.waiting();
        if waiting.is_empty() {
            return;
        }
        let Ok((answered, refused)) = page.with(&edit, &ticks.open) else {
            continue;
        };
        if !refused.is_empty() {
            continue;
        }
        let now = answered.shut();
        for question in waiting {
            let opens = |one: &&str| ticks.waits(one) && !now.contains_key(*one);
            if question.iter().any(opens) {
                ticks.ask(&answered, &format!("after {edit:?}"), &question);
            }
        }
        if now.len() < shut.len() {
            (page, shut) = (answered, now);
        }
    }
    // Rows that open one after the other.
    if !ticks.waiting().is_empty() {
        let page = with_every_row(&page, shown, &ticks.open);
        ticks.ask_all(&page, "with every row");
    }
}

#[test]
fn every_tick_has_its_x_on_the_paper() {
    if crate::test_isolation::isolate() {
        return;
    }
    setup();
    let mut faults = BTreeSet::new();
    let mut counts = [0; 3];
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let start = std::time::Instant::now();
        let shown = print_key_sources::shown_fields(schema_entry(code).expect("schema"));
        let groups = one_answer_groups(kind);
        let mut questions: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (key, field) in &shown {
            if matches!(field["t"].as_str(), Some("chk" | "radio")) {
                let group = groups.get(key).map_or(asked_with(key), |(group, _)| group);
                questions.entry(group).or_default().push(key);
            }
        }
        let reasons = reasons(code);
        let left_out = |key: &&str| {
            let mut named = WITHOUT_X.iter();
            reasons.contains_key(*key) || named.any(|(form, tick, _)| *form == code && tick == key)
        };
        let mut ticks = Ticks {
            kind,
            open: shown.keys().cloned().collect(),
            without_box: questions
                .values()
                .flatten()
                .copied()
                .filter(left_out)
                .collect(),
            questions: questions.into_values().collect(),
            shown: BTreeSet::new(),
            refused: BTreeMap::new(),
            faults: BTreeSet::new(),
        };
        set_every_tick(&mut ticks, &shown);
        let never: Vec<&str> = (ticks.questions.concat().into_iter())
            .filter(|answer| ticks.waits(answer))
            .collect();
        for (sum, part) in counts.iter_mut().zip([&ticks.shown, &ticks.without_box]) {
            *sum += part.len();
        }
        counts[2] += never.len();
        eprintln!(
            "{code}: {} with an X, {} without a box, {:.1} s",
            ticks.shown.len(),
            ticks.without_box.len(),
            start.elapsed().as_secs_f32()
        );
        faults.extend(never.into_iter().map(|answer| {
            let why = ticks.refused.get(answer);
            format!("{code} {answer}: never ticked: {why:?}")
        }));
        faults.append(&mut ticks.faults);
    }
    eprintln!("with an X, without a box, never ticked: {counts:?}");
    let faults: Vec<String> = faults.into_iter().collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
