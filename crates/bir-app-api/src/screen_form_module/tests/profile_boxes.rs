//! A box the tax profile fills opens for typing, and what a filer types there
//! is kept whole: in the return, in the profile after "Save to profile", on the
//! paper and in the filed file. BIR's page keeps such a box closed and writes
//! the profile's text into it whole, whatever `maxlength` it carries.
//!
//! And what every form's Check says of an email address: a whole one passes,
//! one that is cut or holds what nobody can see is named.

use super::whole_texts_on_paper::{OnPaper, Page, digits, on_paper, reasons, squeezed, words};
use super::*;

/// `maxlength` of each box as BIR's page has it.
fn official_lengths(code: &str) -> BTreeMap<String, usize> {
    let forms: Vec<Value> =
        serde_json::from_str(include_str!("../../../../../forms/forms-schema.json")).unwrap();
    let form = forms.iter().find(|form| form["c"] == code).expect("a form");
    print_key_sources::shown_fields(form)
        .into_iter()
        .filter_map(|(key, field)| Some((key, field["m"].as_u64()? as usize)))
        .collect()
}

/// A box the tax profile fills with a name, an address, a line of business, a
/// phone number or an email address.
struct ProfileBox {
    key: String,
    field: Value,
    path: String,
}

fn profile_boxes(kind: AgentFormKind) -> Vec<ProfileBox> {
    let def = kind.definition();
    print_key_sources::shown_fields(schema_entry(kind.form_code()).expect("schema"))
        .into_iter()
        .filter(|(_, field)| {
            let t = field["t"].as_str().unwrap_or("text");
            matches!(t, "text" | "email" | "phone" | "int")
        })
        .filter_map(|(key, field)| {
            let bound = def.bindings.get(&key)?;
            let Binding::Text { path, .. } = &bound.binding else {
                return None;
            };
            let code = path.ends_with("zip_code") || path.ends_with("rdo_code");
            (bound.lock == Some(agent::Lock::Profile) && !code).then(|| ProfileBox {
                path: path.clone(),
                key,
                field,
            })
        })
        .collect()
}

impl ProfileBox {
    /// A text longer than BIR's page has letters for in the box.
    fn text(&self, number: usize, official: Option<usize>) -> String {
        if self.path.contains("email") {
            return address_of(100);
        }
        if self.path.contains("contact_number") {
            return digits(number, official.unwrap_or(20).max(6) + 5);
        }
        words(number, official.unwrap_or(120) + 15)
    }

    /// What the page's input holds of `text`: no letter past the box's length.
    fn typed(&self, text: &str) -> String {
        let most = self.field["m"].as_u64().map_or(usize::MAX, |m| m as usize);
        text.chars().take(most).collect()
    }
}

/// A whole email address of `length` letters.
fn address_of(length: usize) -> String {
    let place = "@accounting.sample-company.example.com";
    let name = "santos.accounting.and.tax.services.".repeat(6);
    let name = &name[..length - place.len()];
    format!("{}{place}", name.replace(".@", "x@").trim_end_matches('.'))
}

/// What Check says of the email of a return whose email box holds `address`, with the boxes it names.
fn check_of(kind: AgentFormKind, draft: &Value, address: &str) -> Vec<(String, Value)> {
    let mut draft = draft.clone();
    let path = if draft.get("email_address").is_some() {
        "email_address"
    } else {
        "email"
    };
    draft[path] = json!(address);
    let errors = evaluate_here(kind, &mut draft, &BTreeSet::new())
        .expect("a checked return")
        .1;
    (errors.as_array().into_iter().flatten())
        .filter(|error| error["field"] == path)
        .map(|error| {
            let message = error["message"].as_str().expect("a sentence");
            (message.to_string(), error["keys"].clone())
        })
        .collect()
}

/// The number of the item an email box stands in on the form's page.
fn item_of(code: &str, key: &str) -> Option<String> {
    let entry = schema_entry(code)?;
    let parts = entry["parts"].as_array()?.iter();
    parts
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
        .find(|item| {
            let fields = item["f"].as_array().into_iter().flatten();
            fields.into_iter().any(|field| field["k"] == key)
        })
        .and_then(|item| item["no"].as_str().map(str::to_string))
}

#[test]
fn what_is_typed_over_a_text_of_the_tax_profile_is_whole_on_every_form() {
    if crate::test_isolation::isolate() {
        return;
    }
    let mut faults = Vec::new();
    let (mut forms, mut boxes, mut longer, mut saved) = (0, 0, 0, 0);
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        setup();
        let opened = if code == "2307" {
            json!({"draft": print_key_sources::sample_drafts(code)[0]})
        } else {
            open(code, page_period_of(code))
        };
        let official = official_lengths(code);
        let off_paper = reasons(code);
        let page = Page::of(kind, &opened["draft"]);
        let of_profile = profile_boxes(kind);
        let open_keys: BTreeSet<String> = of_profile.iter().map(|one| one.key.clone()).collect();
        forms += usize::from(!of_profile.is_empty());
        for (at, one) in of_profile.iter().enumerate() {
            let key = one.key.as_str();
            let text = one.text(at, official.get(key).copied());
            boxes += 1;
            longer += usize::from(official.get(key).is_some_and(|most| text.len() > *most));
            let edit = Map::from_iter([(key.to_string(), json!(one.typed(&text)))]);
            let (after, refused) = page.with(&edit, &open_keys).expect("the page");
            let mut fault = |what: &str, found: String| {
                faults.push(format!("{code} {key} {}: {what}: {found}", one.path));
            };
            if let Some(why) = refused.get(key) {
                fault("refused", why.to_string());
                continue;
            }
            if squeezed(&after.shows(key)) != squeezed(&text) {
                fault("the page", after.shows(key));
                continue;
            }
            // 1601EQ files its line of business as BIR's program does, `%20` for a space.
            let escaped = bir_core::official_xml::js_escape(&text);
            let filed = after.filed();
            let lines: Vec<String> = filed.values().map(|v| squeezed(v)).collect();
            match on_paper(&text, &lines) {
                _ if filed.values().any(|v| *v == escaped) => {}
                OnPaper::Whole => {}
                cut => fault("the filed file", format!("{cut:?}")),
            }
            if !off_paper.contains_key(key) {
                match on_paper(&text, &after.paper()) {
                    OnPaper::Whole => {}
                    cut => fault("the paper", format!("{cut:?}")),
                }
            }
            if opened["profile_save"][key].is_null() {
                continue;
            }
            setup();
            let kept = save(code, after.draft());
            let answer = call(
                "screen_form_save_to_profile",
                vec![
                    code.into(),
                    YEAR.into(),
                    page_period_of(code).into(),
                    json(kept["draft"].clone()),
                    json(json!([key])),
                ],
            );
            if let Err(why) = answer {
                fault("Save to profile", why.to_string());
                continue;
            }
            saved += 1;
            let profile = with_database(|db| {
                db.get_profile_for_year(TIN, YEAR as u16)
                    .map_err(|error| HostError::new(error.to_string()))
            })
            .unwrap()
            .expect("the profile");
            let profile = serde_json::to_value(profile).unwrap();
            let held = profile.as_object().unwrap().values();
            if !held
                .filter_map(Value::as_str)
                .any(|v| squeezed(v) == squeezed(&text))
            {
                fault("the profile", "without it".to_string());
            }
        }
    }
    eprintln!(
        "{forms} forms, {boxes} boxes, {longer} texts longer than BIR's box, {saved} saved to the profile"
    );
    assert!(
        faults.is_empty(),
        "{} faults\n{}",
        faults.len(),
        faults.join("\n")
    );
    assert_eq!(forms, 44);
}

/// Addresses no return can carry, and the word that tells the filer why where it is not plain to see.
const NOT_WHOLE: &[(&str, &str)] = &[
    ("santos.accounting@ex", ""),
    ("new.address@example.", ""),
    ("new.address\u{1F600}@example.com", "cannot carry"),
    ("new.address@exam\u{1F600}ple.com", "cannot carry"),
    ("new.\u{A0}address@example.com", "hidden"),
    ("new.address@\u{2009}example.com", "hidden"),
    ("new.\u{200B}address@example.com", "hidden"),
    ("new.\taddress@example.com", "hidden"),
];

#[test]
fn check_takes_a_whole_email_address_and_names_any_other_on_every_form() {
    if crate::test_isolation::isolate() {
        return;
    }
    setup();
    let whole = [
        "filer@example.com".to_string(),
        address_of(55),
        address_of(100),
        "name@firm.online".to_string(),
        "first.last+bir@mail.example.com.ph".to_string(),
    ];
    let mut faults = Vec::new();
    let mut forms = 0;
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        // The certificate goes to a payee, not to BIR, and carries no email address.
        if code == "2307" {
            continue;
        }
        forms += 1;
        let draft = open(code, page_period_of(code))["draft"].clone();
        for address in &whole {
            let said = check_of(kind, &draft, address);
            if !said.is_empty() {
                faults.push(format!("{code} refuses {address}: {said:?}"));
            }
        }
        for (address, word) in NOT_WHOLE {
            let said = check_of(kind, &draft, address);
            if said.len() != 1 || !said[0].0.contains(word) {
                faults.push(format!("{code} says of {address:?}: {said:?}"));
                continue;
            }
            // The sentence stands under the email box, and an item it names is that box's, where the page numbers it.
            let (sentence, keys) = &said[0];
            let boxes: Vec<&str> = (keys.as_array().into_iter().flatten())
                .filter_map(Value::as_str)
                .collect();
            let (words, _) = bir_core::validation::sentence_and_reason(sentence);
            let words = words.to_lowercase();
            let named = words
                .split_once("item ")
                .and_then(|(_, rest)| rest.split(|ch: char| !ch.is_alphanumeric()).next());
            let right = if boxes.is_empty() {
                sentence.contains("in the tax profile")
            } else {
                boxes.iter().all(|key| key.to_lowercase().contains("mail"))
                    && named.is_none_or(|named| {
                        let mut items = boxes.iter().filter_map(|key| item_of(code, key));
                        items.any(|item| item.is_empty() || item.to_lowercase() == named)
                    })
            };
            if !right {
                faults.push(format!("{code}: {sentence:?} stands under {boxes:?}"));
            }
        }
        let long = check_of(kind, &draft, &address_of(101));
        if long.len() != 1 || !long[0].0.contains("at most 100") {
            faults.push(format!("{code} says of 101 letters: {long:?}"));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert_eq!(forms, 43);
}

/// Check's sentences on a return whose `field` holds `length` letters.
fn said_of(kind: AgentFormKind, draft: &Value, field: &str, length: usize) -> Vec<String> {
    let mut draft = draft.clone();
    draft[field] = json!("A".repeat(length));
    let errors = evaluate_here(kind, &mut draft, &BTreeSet::new())
        .expect("a checked return")
        .1;
    (errors.as_array().into_iter().flatten())
        .map(|error| error["message"].as_str().expect("a sentence").to_string())
        .collect()
}

#[test]
fn check_names_the_length_of_a_name_or_address_too_long_on_every_form() {
    if crate::test_isolation::isolate() {
        return;
    }
    setup();
    let (mut faults, mut forms) = (Vec::new(), BTreeSet::new());
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let draft = if code == "2307" {
            print_key_sources::sample_drafts(code)[0].clone()
        } else {
            open(code, page_period_of(code))["draft"].clone()
        };
        let fields = draft.as_object().expect("a draft").iter();
        let fields = fields.filter(|(field, value)| {
            let text = field.contains("name") || field.contains("address");
            text && !field.contains("mail") && value.is_string()
        });
        for (field, _) in fields {
            let short = said_of(kind, &draft, field, 20);
            let new = |length: usize| {
                let mut said = said_of(kind, &draft, field, length);
                said.retain(|sentence| !short.contains(sentence));
                said
            };
            if new(400).is_empty() {
                continue;
            }
            let (mut taken, mut refused) = (20, 400);
            while refused - taken > 1 {
                let middle = usize::midpoint(taken, refused);
                if new(middle).is_empty() {
                    taken = middle;
                } else {
                    refused = middle;
                }
            }
            forms.insert(code);
            let said = new(refused);
            eprintln!("{code}\t{field}\t{taken}\t{said:?}");
            let added = format!(
                "{}has {refused} characters; this box takes at most {taken}.)",
                bir_core::validation::LENGTH_REASON
            );
            // The forms with words of their own for a long text name the length in one of two ways.
            let own = [
                format!("at most {taken} characters"),
                format!("{taken}-character"),
            ];
            let right = |one: &String| {
                let (sentence, reason) = bir_core::validation::sentence_and_reason(one);
                if reason.is_empty() {
                    own.iter().any(|words| sentence.contains(words))
                } else {
                    reason == added
                }
            };
            if !said.iter().all(right) {
                faults.push(format!("{code} {field} takes {taken} letters: {said:?}"));
            }
            let empty = said_of(kind, &draft, field, 0);
            if (empty.iter()).any(|one| one.contains(bir_core::validation::LENGTH_REASON)) {
                faults.push(format!("{code} {field} empty: {empty:?}"));
            }
            // The length stands after the sentence of the empty box, with the same item number.
            // 1707 and 2200C say of an empty box that it is required, so they have words of their own.
            for one in &said {
                let (sentence, length) = bir_core::validation::sentence_and_reason(one);
                if !length.is_empty()
                    && !["1707", "2200C"].contains(&code)
                    && !empty.iter().any(|e| e == sentence)
                {
                    faults.push(format!("{code} {field}: {one:?}, empty: {empty:?}"));
                }
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} faults\n{}",
        faults.len(),
        faults.join("\n")
    );
    // The texts of the tax profile have a limit on the seven forms whose file holds 160 letters of
    // an address; the other limits are on texts the filer types.
    let limited = [
        "1600PT", "1600VT", "1606", "1701Q", "1706", "1707", "2000OT", "2200C", "2200M", "2200P",
        "2552",
    ];
    assert_eq!(forms, BTreeSet::from(limited));
}
