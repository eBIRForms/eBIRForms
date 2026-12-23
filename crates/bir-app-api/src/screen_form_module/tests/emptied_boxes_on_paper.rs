//! What a return no longer files is off its paper.
//!
//! On all 44 forms a return gets a text of its own in every box that takes one
//! and an amount of its own in every box for one. Then each answer of the page
//! is changed, what the new answer opens is filled, and the answer is changed
//! back. What the filed return leaves out after such a change must not stand on
//! the paper: no text, no amount, no X. The draft may keep it for a filer who
//! changes back.
//!
//! The returns are the samples whose open boxes differ, a new return with the
//! answers that open the most boxes, and the ones of [`OPENED_TOGETHER`].

use super::ticks_on_paper::{Paper, asked_with, is_ticked, pressed};
use super::whole_texts_on_paper::{
    OPENED_TOGETHER, Page, TextBox, digits, kind_of, squeezed, text_boxes, texts, type_into,
};
use super::*;

/// The letters that tell a text from every other one on the paper.
const PIECE: usize = 8;

/// What the paper keeps, as the page does: an employer of 1701 whose row has no
/// answer to "Taxpayer or Spouse", or whose return has no ATC. Check refuses
/// the return until it is answered. By form, the answers taken away and the
/// boxes of the row and of its totals, whose amount is the row's.
const KEPT_UNTIL_ANSWERED: (&str, &[&str], &[&str]) = (
    "1701",
    &[
        "no frm1701:chkPg2IShed1a_1Spouse",
        "no frm1701:chkPg2IShed2a_2Spouse",
        "no frm1701:rdoPg1I7ATC_II011",
    ],
    &[
        "frm1701:chkPg2IShed1a_",
        "frm1701:txtPg2IShed1a_",
        "frm1701:chkPg2IShed2a_",
        "frm1701:txtPg2IShed2a_",
        "frm1701:txtPg2IShed1c_",
        "frm1701:txtPg2IShed2_4",
        "frm1701:txtPg4IPart7_5",
    ],
);

/// A form, the boxes of its page and what is typed into them.
struct Form<'a> {
    kind: AgentFormKind,
    shown: &'a BTreeMap<String, Value>,
    open: BTreeSet<String>,
    texts: Vec<TextBox<'a>>,
    amounts: Map<String, Value>,
    /// The answers of each question; a check box is a question of its own.
    questions: Vec<Vec<&'a str>>,
}

/// One change of a page and, for an answer, the way back.
struct Change {
    name: String,
    edit: Map<String, Value>,
    back: Option<Map<String, Value>>,
}

/// Whether a filed value says nothing: no text, no tick, an amount of zero.
fn is_empty(value: &str) -> bool {
    let nothing = |c| matches!(c, ' ' | '0' | '.' | ',' | '-');
    value == "false" || value.chars().all(nothing)
}

/// The start of a filed value as the paper has it: an amount without its centavos.
fn piece(value: &str) -> String {
    let plain = value.replace(',', "");
    let text = match plain.split_once('.') {
        Some((pesos, _)) if plain.parse::<f64>().is_ok() => pesos,
        _ => value,
    };
    squeezed(text).chars().take(PIECE).collect()
}

impl<'a> Form<'a> {
    fn of(kind: AgentFormKind, shown: &'a BTreeMap<String, Value>) -> Self {
        let groups = one_answer_groups(kind);
        let mut questions: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut amounts = Map::new();
        for (number, (key, field)) in shown.iter().enumerate() {
            match kind_of(field) {
                "chk" | "radio" => {
                    let group = groups.get(key).map_or(asked_with(key), |(group, _)| group);
                    questions.entry(group).or_default().push(key);
                }
                "money" | "num" => {
                    amounts.insert(key.clone(), json!(digits(number, 6)));
                }
                "int" | "pct" => {
                    amounts.insert(key.clone(), json!("10"));
                }
                _ => {}
            }
        }
        Self {
            kind,
            shown,
            open: shown.keys().cloned().collect(),
            texts: text_boxes(shown),
            amounts,
            questions: questions.into_values().collect(),
        }
    }

    /// `page` after `edit`, if it takes all of it.
    fn after(&self, page: &Page, edit: &Map<String, Value>) -> Option<Page> {
        let (after, refused) = page.with(edit, &self.open).ok()?;
        refused.is_empty().then_some(after)
    }

    /// `page` with the answers that open more boxes than they shut.
    fn opened(&self, mut page: Page) -> Page {
        let mut fields: Vec<(&String, &Value)> = self.shown.iter().collect();
        fields.sort_by_key(|(_, field)| field["place"].as_u64());
        let mut shut = page.shut().len();
        for (key, field) in fields {
            if !matches!(kind_of(field), "chk" | "radio" | "sel") {
                continue;
            }
            for answer in print_key_sources::trials(field, "").into_iter().take(8) {
                let edit = Map::from_iter([(key.clone(), json!(answer))]);
                if let Some(answered) = self.after(&page, &edit) {
                    let now = answered.shut().len();
                    if now < shut {
                        (page, shut) = (answered, now);
                    }
                }
            }
        }
        page
    }

    /// `page` with a text and an amount in every box it opens for them.
    fn typed(&self, page: &Page) -> Page {
        let boxes: Vec<&TextBox> = self.texts.iter().collect();
        type_into(page, &boxes, &self.amounts, &self.open).0
    }

    /// The returns whose answers are changed.
    fn returns(&self) -> Vec<(String, Page)> {
        let code = self.kind.form_code();
        let mut returns = Vec::new();
        let mut seen = BTreeSet::new();
        let samples = print_key_sources::sample_drafts(code);
        for (at, draft) in samples.iter().enumerate() {
            let page = Page::of(self.kind, draft);
            let shut: Vec<String> = page.shut().keys().cloned().collect();
            if seen.insert(shut) {
                returns.push((format!("sample {at}"), self.typed(&page)));
            }
        }
        // The certificate is not opened for a period.
        if code != "2307" {
            let new = Page::of(self.kind, &open(code, page_period_of(code))["draft"]);
            let opened = self.typed(&self.opened(new.clone()));
            returns.push(("a new return".to_string(), opened));
            for (_, answers) in OPENED_TOGETHER.iter().filter(|(form, _)| *form == code) {
                let page = answers.iter().fold(new.clone(), |page, (key, answer)| {
                    let edit = Map::from_iter([(key.to_string(), json!(answer))]);
                    page.with(&edit, &self.open).expect("the page").0
                });
                let opened = self.typed(&self.opened(page));
                returns.push(("a return with its answers".to_string(), opened));
            }
        }
        returns
    }

    /// Each answer of `page` changed, all its texts and amounts emptied, and each of them alone.
    fn changes(&self, page: &Page) -> Vec<Change> {
        let mut changes = Vec::new();
        for question in &self.questions {
            let now = question.iter().copied().find(|one| is_ticked(page, one));
            let others = (question.iter().copied())
                .filter(|one| Some(*one) != now)
                .map(Some);
            for answer in others.chain(now.is_some().then_some(None)) {
                let name = answer.map_or(format!("no {}", question[0]), str::to_string);
                changes.push(Change {
                    name,
                    edit: pressed(question, answer),
                    back: Some(pressed(question, now)),
                });
            }
        }
        let lists = (self.shown.iter()).filter(|(_, field)| kind_of(field) == "sel");
        for (key, field) in lists {
            let now = page.values[key].as_str().unwrap_or_default();
            let offered = print_key_sources::trials(field, now).into_iter().take(4);
            for answer in offered.chain([String::new()]) {
                changes.push(Change {
                    name: format!("{key} = {answer:?}"),
                    edit: Map::from_iter([(key.clone(), json!(answer))]),
                    back: Some(Map::from_iter([(key.clone(), json!(now))])),
                });
            }
        }
        let typed = || {
            let texts = self.texts.iter().map(|one| one.key.to_string());
            texts.chain(self.amounts.keys().cloned())
        };
        changes.push(Change {
            name: "every box emptied".to_string(),
            edit: typed().map(|key| (key, json!(""))).collect(),
            back: None,
        });
        changes.extend(typed().map(|key| Change {
            name: format!("{key} emptied"),
            edit: Map::from_iter([(key, json!(""))]),
            back: None,
        }));
        changes
    }

    /// `after` with an answer, a text and an amount in every box that it opens
    /// and `before` keeps shut, if it opens any.
    fn filled(&self, before: &Page, after: &Page) -> Option<Page> {
        let shut = before.shut();
        let mut page = after.clone();
        let mut any = false;
        // An answer may open others.
        for _ in 0..4 {
            let now = page.shut();
            let opens = |key: &str| shut.contains_key(key) && !now.contains_key(key);
            let mut answered = false;
            for question in &self.questions {
                if question.iter().any(|one| is_ticked(&page, one)) {
                    continue;
                }
                let answers = question.iter().filter(|one| opens(one));
                let most_open = answers
                    .filter_map(|one| self.after(&page, &pressed(question, Some(*one))))
                    .min_by_key(|page| page.shut().len());
                if let Some(most_open) = most_open {
                    page = most_open;
                    answered = true;
                }
            }
            any |= answered;
            if !answered {
                break;
            }
        }
        let now = page.shut();
        let opens = |key: &str| shut.contains_key(key) && !now.contains_key(key);
        let boxes: Vec<&TextBox> = self.texts.iter().filter(|one| opens(one.key)).collect();
        let amounts: Map<String, Value> = (self.amounts.iter())
            .filter(|(key, _)| opens(key))
            .map(|(key, amount)| (key.clone(), amount.clone()))
            .collect();
        if !boxes.is_empty() {
            page = type_into(&page, &boxes, &amounts, &self.open).0;
        } else if !amounts.is_empty() {
            page = page.with(&amounts, &self.open).ok()?.0;
        }
        (any || !boxes.is_empty() || !amounts.is_empty()).then_some(page)
    }

    /// What `before` files, `after` leaves out and the paper of `after` still
    /// has. `alone` is the box that was emptied by itself.
    fn left_on_paper(
        &self,
        before: &Page,
        after: &Page,
        alone: Option<&str>,
        count: &mut usize,
    ) -> Vec<String> {
        let (was, now) = (before.filed(), after.filed());
        let gone: Vec<(&String, &String)> = (was.iter())
            .filter(|(key, value)| {
                !is_empty(value) && now.get(*key).is_none_or(|value| is_empty(value))
            })
            .collect();
        if gone.iter().all(|(key, _)| Some(key.as_str()) == alone) {
            return Vec::new();
        }
        *count += gone.len();
        let filed: Vec<String> = now.values().map(|value| squeezed(value)).collect();
        let printed = after.printed();
        let (texts, paper) = (texts(&printed), Paper::of(self.kind, &printed));
        let mut left = Vec::new();
        for (key, value) in gone {
            let is_tick = |field: &Value| matches!(kind_of(field), "chk" | "radio");
            if self.shown.get(key).is_some_and(is_tick) {
                if paper.boxes.get(key) == Some(&true) {
                    left.push(format!("{key}: its X"));
                }
                continue;
            }
            let piece = piece(value);
            // A few letters may stand anywhere: they are looked for in their own box.
            let own = paper.held.get(key);
            let stands = if piece.len() < 5 {
                own.is_some_and(|text| !is_empty(text) && text.contains(&piece))
            } else {
                texts.iter().any(|text| text.contains(&piece))
                    && !filed.iter().any(|value| value.contains(&piece))
            };
            if stands {
                left.push(format!("{key}: {value:?}"));
            }
        }
        left
    }
}

#[test]
fn what_a_return_no_longer_files_is_off_its_paper() {
    if crate::test_isolation::isolate() {
        return;
    }
    setup();
    let mut faults: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut kept = BTreeSet::new();
    let mut all = 0;
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let start = std::time::Instant::now();
        let shown = print_key_sources::shown_fields(schema_entry(code).expect("schema"));
        let form = Form::of(kind, &shown);
        let (mut returns, mut changes, mut count) = (0, 0, 0);
        for (name, page) in form.returns() {
            returns += 1;
            for change in form.changes(&page) {
                let Some(after) = form.after(&page, &change.edit).or_else(|| {
                    // The answers beside the one pressed may be shut.
                    let (after, _) = page.with(&change.edit, &form.open).ok()?;
                    change.back.is_some().then_some(after)
                }) else {
                    continue;
                };
                changes += 1;
                let alone = (change.edit.len() == 1 && change.back.is_none())
                    .then(|| change.edit.keys().next().expect("a box").as_str());
                let mut tell = |left: Vec<String>, way: &str| {
                    let (form, unanswered, row) = KEPT_UNTIL_ANSWERED;
                    let unanswered = code == form
                        && way.is_empty()
                        && unanswered.contains(&change.name.as_str());
                    for one in left {
                        if unanswered && row.iter().any(|start| one.starts_with(start)) {
                            kept.insert(one);
                            continue;
                        }
                        (faults.entry(format!("{code} {one}")).or_default())
                            .insert(format!("{name}, {}{way}", change.name));
                    }
                };
                tell(form.left_on_paper(&page, &after, alone, &mut count), "");
                let Some(back) = &change.back else {
                    continue;
                };
                let Some(filled) = form.filled(&page, &after) else {
                    continue;
                };
                if let Ok((back, _)) = filled.with(back, &form.open) {
                    let left = form.left_on_paper(&filled, &back, None, &mut count);
                    tell(left, " and back");
                }
            }
        }
        all += count;
        eprintln!(
            "{code}: {returns} returns, {changes} changes, {count} boxes emptied, {:.1} s",
            start.elapsed().as_secs_f32()
        );
    }
    eprintln!("{all} boxes emptied, {} left on the paper", faults.len());
    for one in &kept {
        eprintln!("kept until the row is answered: {one}");
    }
    assert!(!kept.is_empty(), "nothing is kept: the exception can go");
    let faults: Vec<String> = (faults.into_iter())
        .map(|(left, after)| {
            let first = after.first().expect("a change");
            format!("{left}, still printed after {first} ({} ways)", after.len())
        })
        .collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert!(all > 1_000, "only {all} boxes emptied");
}
