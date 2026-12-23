//! Every text a filer types is whole on the paper.
//!
//! Each box of a form's page that takes a text gets the longest text it takes:
//! as many letters as the official form allows, or [`LONG`] letters where it
//! sets no length. The text goes the app's own way, from the page into the
//! return and from the return to the sheet, and all its letters must stand
//! there: in one box, or one after the other over the lines of one item.

use super::*;

/// The letters typed into a box whose length the official form does not set.
const LONG: usize = 120;

/// Letters that only this box of the form gets: words of four to nine
/// letters, so a line can end between them, `length` with the spaces.
fn words(number: usize, length: usize) -> String {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(number as u64 + 1);
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut text = String::new();
    let mut word = 0;
    while text.len() < length {
        let left = length - text.len();
        if word == 0 && !text.is_empty() && left > 1 {
            text.push(' ');
        }
        if word == 0 {
            word = 4 + next() % 6;
        }
        text.push(char::from(b'A' + (next() % 26) as u8));
        word -= 1;
    }
    text.truncate(length);
    text
}

/// What to type into a box of this kind, its longest first.
fn longest(field: &Value, number: usize) -> Vec<String> {
    let length = field["m"].as_u64().map_or(LONG, |length| length as usize);
    let letters = words(number, length);
    let digits: String = (0..length)
        .map(|at| char::from(b'1' + ((number * 7 + at * at + at * number) % 9) as u8))
        .collect();
    match field["t"].as_str().unwrap_or("text") {
        "email" => {
            let packed: String = letters
                .to_ascii_lowercase()
                .chars()
                .filter(|c| *c != ' ')
                .collect();
            let at = "@letters.example.com";
            let name = length.saturating_sub(at.len()).min(64).min(packed.len());
            vec![format!("{}{at}", &packed[..name])]
        }
        "phone" => vec![digits],
        _ => vec![letters, digits],
    }
}

/// The letters and digits of a text, in capitals.
fn squeezed(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect()
}

/// The texts of the filled sheet, a box each, in the order they are printed.
fn printed_texts(slug: &str, fields: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let sheet = bir_sheet::embedded_sheet(slug).map_err(|error| format!("{error:?}"))?;
    let filled = bir_sheet::fill_sheet(&sheet, fields).map_err(|error| format!("{error:?}"))?;
    let mut texts = Vec::new();
    for paper in &filled.papers {
        let boxes = paper
            .pages
            .iter()
            .flat_map(|page| &page.cells)
            .chain(paper.strips.iter().flat_map(|strip| &strip.cells));
        for cell in boxes {
            let text: String = cell.runs.iter().map(|run| run.text.text.as_str()).collect();
            let text = squeezed(&text);
            if !text.is_empty() {
                texts.push(text);
            }
        }
    }
    Ok(texts)
}

/// How a typed text stands on the paper.
#[derive(Debug, PartialEq, Eq)]
enum OnPaper {
    Whole,
    /// Only these letters of it.
    Cut(String),
    Nowhere,
}

/// Looks for `wanted` in one box or, a piece to a box, over several.
fn on_paper(wanted: &str, texts: &[String]) -> OnPaper {
    if texts.iter().any(|text| text.contains(wanted)) {
        return OnPaper::Whole;
    }
    let mut rest = wanted;
    let mut used = BTreeSet::new();
    while !rest.is_empty() {
        // The box that holds the most of what is left, from its beginning on.
        let Some((held, at)) = texts
            .iter()
            .enumerate()
            .filter(|(at, _)| !used.contains(at))
            .filter_map(|(at, text)| {
                (1..=rest.len())
                    .rev()
                    .find(|n| {
                        text.ends_with(&rest[..*n]) || (*n == rest.len() && text.contains(rest))
                    })
                    .map(|n| (n, at))
            })
            .max_by_key(|(held, at)| (*held, std::cmp::Reverse(*at)))
            .filter(|(held, _)| *held >= rest.len().min(3))
        else {
            break;
        };
        used.insert(at);
        rest = &rest[held..];
    }
    if rest.is_empty() {
        return OnPaper::Whole;
    }
    // Four letters in a row are no chance: no other box holds them.
    let piece = wanted.len().min(4);
    let held: Vec<bool> = {
        let mut held = vec![false; wanted.len()];
        for from in 0..=wanted.len() - piece {
            if texts
                .iter()
                .any(|text| text.contains(&wanted[from..from + piece]))
            {
                held[from..from + piece].fill(true);
            }
        }
        held
    };
    if held.iter().any(|held| *held) {
        OnPaper::Cut(
            wanted
                .chars()
                .zip(&held)
                .map(|(letter, held)| if *held { letter } else { '.' })
                .collect(),
        )
    } else {
        OnPaper::Nowhere
    }
}

#[test]
#[ignore = "probe"]
fn probe_every_text() {
    use_ephemeral_database();
    clear_trigger_records();
    install_profile();
    let only = std::env::var("ONLY_FORM").unwrap_or_default();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        if !only.is_empty() && !only.split(',').any(|form| form == code) {
            continue;
        }
        let start = std::time::Instant::now();
        let slug = crate::bir_module::print_slug_for(code).expect("print sheet");
        let form = schema_entry(code).expect("schema");
        let shown = print_key_sources::shown_fields(form);
        let every_key: BTreeSet<String> = shown.keys().cloned().collect();
        let mut drafts = print_key_sources::sample_drafts(code);
        if code != "2307" {
            drafts.push(open(code, page_period_of(code))["draft"].clone());
        }
        let texts: Vec<(usize, &String, &Value)> = shown
            .iter()
            .enumerate()
            .filter(|(_, (_, field))| {
                matches!(
                    field["t"].as_str().unwrap_or("text"),
                    "text" | "email" | "phone"
                )
            })
            .map(|(number, (key, field))| (number, key, field))
            .collect();
        let mut done: BTreeMap<&String, String> = BTreeMap::new();
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for (sample, draft) in drafts.iter().enumerate() {
            for (number, key, field) in &texts {
                if done
                    .get(*key)
                    .is_some_and(|told| !told.starts_with("refused") && !told.starts_with("blank"))
                {
                    continue;
                }
                let mut told = String::from("refused");
                for typed in longest(field, *number) {
                    let mut changed = draft.clone();
                    let edits = Map::from_iter([((*key).clone(), json!(typed))]);
                    let rejected =
                        match apply_screen_edits(kind, &mut changed, &edits, true, &every_key) {
                            Ok(rejected) => rejected,
                            Err(error) => {
                                told = format!("refused: {error:?}");
                                continue;
                            }
                        };
                    if let Some(why) = rejected.get(*key) {
                        told = format!("refused: {why}");
                        continue;
                    }
                    if let Err(error) = agent::compute(kind, &mut changed) {
                        told = format!("refused by the compute: {error}");
                        continue;
                    }
                    let values = values_json(kind, &changed).expect("values");
                    let page = values[key.as_str()]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                    let pool = combs::pool_texts(kind, &changed)[key.as_str()]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                    let shows = if pool.len() > page.len() { pool } else { page };
                    if squeezed(&shows).is_empty() {
                        told = String::from("blank after typing");
                        continue;
                    }
                    let kept = squeezed(&shows) == squeezed(&typed);
                    let fields = match with_database(|db| print_map(db, kind, &changed)) {
                        Ok(printed) => printed.0,
                        Err(error) => {
                            told = format!("no print: {error:?}");
                            break;
                        }
                    };
                    let paper = printed_texts(slug, &fields).expect("a filled sheet");
                    let wanted = squeezed(&typed);
                    told = match on_paper(&wanted, &paper) {
                        OnPaper::Whole => String::from("whole"),
                        OnPaper::Cut(letters) => format!("CUT to {letters} of {typed:?}"),
                        OnPaper::Nowhere => String::from("nowhere"),
                    };
                    if !kept {
                        told = format!("{told} (the page shows {shows:?} of {typed:?})");
                    }
                    break;
                }
                done.insert(key, told);
            }
            let _ = sample;
        }
        for (key, told) in &done {
            let class = told.split([':', ' ']).next().unwrap_or_default();
            *counts.entry(class).or_default() += 1;
            if told != "whole" {
                println!("{code}\t{key}\t{}\t{told}", shown[*key]["m"]);
            }
        }
        println!(
            "FORM {code}: {} texts, {counts:?}, {} samples, {:.1} s",
            texts.len(),
            drafts.len(),
            start.elapsed().as_secs_f32()
        );
    }
}

#[test]
#[ignore = "probe"]
fn probe_profile_texts() {
    use_ephemeral_database();
    clear_trigger_records();
    let email = format!(
        "{}@letters.example.com",
        "abcdefghijklmnopqrstuvwxyzabcdefgh"
    );
    let texts = [
        ("full_name", words(1001, 150)),
        ("registered_address", words(1002, 200)),
        ("line_of_business", words(1003, 100)),
        ("phone", String::from("09171234567890123456")),
        ("email", email),
    ];
    for taxpayer_type in ["Corporation", "Individual"] {
        let mut profile = json!({
            "id": null,
            "tin": {"segment1": "123", "segment2": "456", "segment3": "788", "branch": "00000"},
            "rdo_code": "039",
            "zip_code": "1100",
            "default_form_type": "1601C",
            "taxpayer_type": taxpayer_type,
            "is_vat_registered": true,
            "has_employees": true,
            "withholds_compensation": true,
            "withholds_expanded": true,
            "birth_date": "1980-02-03",
            "business_start_date": "2015-01-02",
        });
        for (fact, text) in &texts {
            profile[*fact] = json!(text);
        }
        with_database(|db| {
            db.save_profile(serde_json::from_value(profile.clone()).expect("a profile"))
                .map(|_| ())
                .map_err(|error| HostError::new(error.to_string()))
        })
        .expect("profile saves");
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            if code == "2307" {
                continue;
            }
            let slug = crate::bir_module::print_slug_for(code).expect("print sheet");
            let opened = call_async(
                "screen_form_open",
                vec![
                    TIN.into(),
                    code.into(),
                    YEAR.into(),
                    page_period_of(code).into(),
                ],
            );
            let draft = match opened {
                Ok(opened) => opened["draft"].clone(),
                Err(error) => {
                    println!("PROFILE {taxpayer_type} {code}: does not open: {error}");
                    continue;
                }
            };
            let fields = with_database(|db| print_map(db, kind, &draft))
                .expect("a print map")
                .0;
            let paper = printed_texts(slug, &fields).expect("a filled sheet");
            let told: Vec<String> = texts
                .iter()
                .map(|(fact, text)| match on_paper(&squeezed(text), &paper) {
                    OnPaper::Whole => format!("{fact} whole"),
                    OnPaper::Cut(letters) => format!("{fact} CUT to {letters}"),
                    OnPaper::Nowhere => format!("{fact} nowhere"),
                })
                .collect();
            println!("PROFILE {taxpayer_type} {code}: {}", told.join("; "));
        }
    }
}
