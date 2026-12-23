//! Every tick and every choice a filer sets stands on the paper.
//!
//! On all 44 forms each check box, and each answer of a question that takes
//! one, is set as a press on the page sets it: on the returns of the samples,
//! on a new return, and behind the answers that open it. Its printed return
//! must have an X that no other answer of the question prints, so the choice
//! shows on the paper and the boxes beside it stay empty.

use super::whole_texts_on_paper::{OPENED_TOGETHER, Page, reasons};
use super::*;

/// A question of a page: one check box, or the answers of which one holds.
struct Question<'a> {
    answers: Vec<&'a str>,
}

/// A box with an X: the printed page, the box and its part.
type Mark = (usize, String, Option<u32>);

/// What became of one answer on one return.
#[derive(Clone, Debug)]
enum Told {
    /// It has an X of its own.
    Marked,
    /// The paper has no X that it has not with this answer, or with none.
    Like(String),
    /// Why the page does not take it.
    Refused(String),
}

const NO_ANSWER: &str = "no answer";

fn marks(page: &Page) -> BTreeSet<Mark> {
    let printed = page.printed();
    let pages = printed.papers.iter().flat_map(|paper| &paper.pages);
    let mut marks = BTreeSet::new();
    for (at, page) in pages.enumerate() {
        let boxes = (page.cells.iter()).filter(|cell| cell.cell.comb_slots.is_empty());
        for cell in boxes {
            let ticked = cell.runs.iter().filter(|run| run.text.text == "X");
            marks.extend(ticked.map(|run| (at, cell.cell.id.clone(), run.slot_index)));
        }
    }
    marks
}

fn is_ticked(value: &Value) -> bool {
    matches!(value.as_str(), Some("true" | "1" | "Y"))
}

impl<'a> Question<'a> {
    /// What the page sends for a press on `answer`: its tick, and the other answers without theirs.
    fn pressed(&self, answer: &str) -> Map<String, Value> {
        let state = |one: &str| json!(if answer == one { "true" } else { "false" });
        (self.answers.iter())
            .map(|one| (one.to_string(), state(one)))
            .collect()
    }

    /// Sets each answer on `page` and compares what the returns print.
    fn ask(&self, page: &Page, open: &BTreeSet<String>) -> Vec<(&'a str, Told)> {
        let shut = page.shut();
        let mut told = Vec::new();
        let mut papers: Vec<(&'a str, BTreeSet<Mark>)> = Vec::new();
        for &answer in &self.answers {
            let why = if shut.contains_key(answer) {
                "shut".to_string()
            } else {
                match page.with(&self.pressed(answer), open) {
                    Err(why) => why,
                    Ok((after, refused)) => match refused.get(answer) {
                        Some(why) => why.as_str().unwrap_or_default().to_string(),
                        None if is_ticked(&after.values[answer]) => {
                            papers.push((answer, marks(&after)));
                            continue;
                        }
                        None => format!("the page shows {}", after.values[answer]),
                    },
                }
            };
            told.push((answer, Told::Refused(why)));
        }
        if let [(answer, _)] = papers[..] {
            let without = page.with(&self.pressed(NO_ANSWER), open);
            let without = without.map_or_else(|_| page.clone(), |(after, _)| after);
            if is_ticked(&without.values[answer]) {
                told.push((
                    answer,
                    Told::Refused("no other answer beside it".to_string()),
                ));
                papers.clear();
            } else {
                papers.push((NO_ANSWER, marks(&without)));
            }
        }
        for (answer, own) in papers.iter().filter(|(answer, _)| *answer != NO_ANSWER) {
            let like = (papers.iter())
                .find(|(other, theirs)| other != answer && own.is_subset(theirs))
                .map(|(other, _)| (*other).to_string());
            told.push((answer, like.map_or(Told::Marked, Told::Like)));
        }
        told
    }
}

/// What became of every answer of a form, on each return it was set on.
#[derive(Default)]
struct Answers<'a>(BTreeMap<&'a str, Vec<(String, Told)>>);

impl<'a> Answers<'a> {
    fn tell(&mut self, page: &Page, name: &str, question: &Question<'a>, open: &BTreeSet<String>) {
        for (answer, told) in question.ask(page, open) {
            let all = self.0.entry(answer).or_default();
            all.push((name.to_string(), told));
        }
    }

    /// Whether no return took one of the question's answers so far.
    fn waits(&self, question: &Question<'a>) -> bool {
        question.answers.iter().any(|answer| {
            self.0.get(answer).is_none_or(|told| {
                told.iter()
                    .all(|(_, told)| matches!(told, Told::Refused(_)))
            })
        })
    }
}

fn answers_of<'a>(
    kind: AgentFormKind,
    questions: &[Question<'a>],
    shown: &BTreeMap<String, Value>,
) -> Answers<'a> {
    let code = kind.form_code();
    let open: BTreeSet<String> = shown.keys().cloned().collect();
    let mut all = Answers::default();
    let mut drafts = print_key_sources::sample_drafts(code);
    if code != "2307" {
        drafts.push(self::open(code, page_period_of(code))["draft"].clone());
    }
    for (at, draft) in drafts.iter().enumerate() {
        let page = Page::of(kind, draft);
        for question in questions {
            all.tell(&page, &format!("return {at}"), question, &open);
        }
    }
    // The answers of the page from its top to its foot: each may open others.
    let mut fields: Vec<(&String, &Value)> = shown.iter().collect();
    fields.sort_by_key(|(_, field)| field["place"].as_u64());
    let offered = (fields.iter())
        .filter(|(_, field)| matches!(field["t"].as_str(), Some("chk" | "radio" | "sel")))
        .flat_map(|(key, field)| {
            let trials = print_key_sources::trials(field, "").into_iter().take(8);
            trials.map(move |answer| ((*key).clone(), json!(answer)))
        });
    let mut page = Page::of(kind, drafts.last().expect("a return"));
    let mut shut = page.shut();
    for (key, answer) in offered {
        let waiting: Vec<&Question> = questions.iter().filter(|one| all.waits(one)).collect();
        if waiting.is_empty() {
            break;
        }
        let name = format!("after {key} = {answer}");
        let edit = Map::from_iter([(key, answer)]);
        let Ok((answered, refused)) = page.with(&edit, &open) else {
            continue;
        };
        if !refused.is_empty() {
            continue;
        }
        let now = answered.shut();
        for question in waiting {
            if question.answers.iter().any(|one| !now.contains_key(*one)) {
                all.tell(&answered, &name, question, &open);
            }
        }
        if now.len() < shut.len() {
            (page, shut) = (answered, now);
        }
    }
    let mut pages = vec![page];
    for (_, answers) in OPENED_TOGETHER.iter().filter(|(form, _)| *form == code) {
        let mut page = Page::of(kind, drafts.last().expect("a return"));
        for (key, answer) in *answers {
            let edit = Map::from_iter([(key.to_string(), json!(answer))]);
            page = page.with(&edit, &open).expect("the page").0;
        }
        pages.push(page);
    }
    for page in &pages {
        for question in questions {
            all.tell(page, "with every answer", question, &open);
        }
    }
    all
}

#[test]
fn every_tick_has_its_own_x_on_the_paper() {
    if crate::test_isolation::isolate() {
        return;
    }
    setup();
    let mut faults = Vec::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let start = std::time::Instant::now();
        let shown = print_key_sources::shown_fields(schema_entry(code).expect("schema"));
        let groups = one_answer_groups(kind);
        let mut by_group: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (key, field) in &shown {
            if matches!(field["t"].as_str(), Some("chk" | "radio")) {
                let group = groups.get(key).map_or(key.as_str(), |(group, _)| group);
                by_group.entry(group).or_default().push(key);
            }
        }
        let questions: Vec<Question> = (by_group.into_values())
            .map(|answers| Question { answers })
            .collect();
        let reasons = reasons(code);
        for (answer, told) in answers_of(kind, &questions, &shown).0 {
            let marked = (told.iter())
                .filter(|(_, told)| matches!(told, Told::Marked))
                .count();
            let like: Vec<String> = (told.iter())
                .filter_map(|(page, told)| match told {
                    Told::Like(other) => Some(format!("{page}: like {other}")),
                    _ => None,
                })
                .collect();
            let class = if like.is_empty() && marked > 0 {
                "marked"
            } else if reasons.contains_key(answer) {
                "not on paper"
            } else if like.is_empty() {
                let whys: BTreeSet<&str> = (told.iter())
                    .filter_map(|(_, told)| match told {
                        Told::Refused(why) => Some(why.as_str()),
                        _ => None,
                    })
                    .collect();
                faults.push(format!("{code} {answer}: never set: {whys:?}"));
                "never set"
            } else {
                faults.push(format!(
                    "{code} {answer}: an X on {marked} returns, none on {}: {}",
                    like.len(),
                    like.join("; ")
                ));
                "without an X"
            };
            *counts.entry(class).or_default() += 1;
        }
        eprintln!(
            "{code}: {} questions, {:.1} s",
            questions.len(),
            start.elapsed().as_secs_f32()
        );
    }
    eprintln!("{counts:?}");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
