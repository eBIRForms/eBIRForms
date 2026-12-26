//! The name, address and line of business of the tax profile go into the filed file as
//! BIR's own page puts them there: whole in one box, or cut over two or three
//! where the page cuts them. `long_profile.jsdom.json` holds what the page gives
//! for made-up profiles (`tools/official-xml/long_profile.py`; jsdom, not mshta).

use super::whole_texts_on_paper::Page;
use super::*;

/// The page cuts the `escape()`d address and may cut inside `%20`: its two boxes
/// then hold the pieces of the escape. Our file has that character whole at the
/// start of the second box. `None` where the page's boxes hold the address.
fn mended(first: &str, second: &str, address: &str) -> Option<[String; 2]> {
    if format!("{first}{second}") == address {
        return None;
    }
    let (kept, piece) = first.split_at(first.rfind('%')?);
    let rest = address.strip_prefix(kept)?;
    let mut letters = rest.chars();
    let broken = bir_core::official_xml::js_escape(&letters.next()?.to_string());
    let of_second = broken.strip_prefix(piece)?;
    (second == format!("{of_second}{}", letters.as_str()))
        .then(|| [kept.to_string(), rest.to_string()])
}

#[test]
fn the_texts_of_the_profile_are_filed_as_birs_page_files_them() {
    if crate::test_isolation::isolate() {
        return;
    }
    let bir: Value =
        serde_json::from_str(include_str!("fixtures/long_profile.jsdom.json")).unwrap();
    let forms = bir["forms"].as_object().unwrap();
    let mut faults = Vec::new();
    let (mut same, mut whole) = (0, BTreeSet::new());
    for (case, text) in bir["cases"].as_object().unwrap() {
        let [name, address, business] =
            ["name", "address", "line_of_business"].map(|key| text[key].as_str().unwrap());
        use_ephemeral_database();
        clear_trigger_records();
        install_profile_with(name, address, business);
        for (form, cases) in forms {
            let Some(wanted) = cases[case].as_object() else {
                continue;
            };
            let code = form.split_once("-v").unwrap().0.to_uppercase();
            let kind = AgentFormKind::from_code(&code).expect("a form");
            let page = Page::of(kind, &open(&code, page_period_of(&code))["draft"]);
            let mut wanted: BTreeMap<String, String> = wanted
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_string()))
                .collect();
            for (key, first) in wanted.clone() {
                let Some(second) = wanted.get(&format!("{key}2")) else {
                    continue;
                };
                if let Some([one, two]) = mended(&first, second, address) {
                    whole.insert(code.clone());
                    wanted.insert(format!("{key}2"), two);
                    wanted.insert(key, one);
                }
            }
            // The page shows the whole text where the file has it in pieces.
            for key in wanted.keys() {
                if wanted
                    .get(&format!("{key}2"))
                    .is_some_and(|two| !two.is_empty())
                {
                    let shown = page.shows(key);
                    let whole = if key.contains("Name") { name } else { address };
                    if shown.to_uppercase() != whole {
                        faults.push(format!("{code} {case} {key} shows {shown:?}"));
                    }
                }
            }
            let mut filed = page.filed();
            // BIR's page copies the `escape()`d line of business as it stands on these two
            // forms (as on 1601EQ); our file has the same letters with plain spaces.
            if ["0619E", "0619F"].contains(&code.as_str())
                && let Some(ours) = filed.get_mut(&format!("frm{code}:txtLineBus"))
            {
                *ours = bir_core::official_xml::js_escape(ours);
            }
            for (key, value) in &wanted {
                if filed.get(key) == Some(value) {
                    same += 1;
                } else {
                    faults.push(format!(
                        "{code} {case} {key}\n   BIR {value:?}\n  ours {:?}",
                        filed.get(key)
                    ));
                }
            }
        }
    }
    eprintln!("{same} boxes the same; a cut inside an escape on {whole:?}");
    assert!(
        faults.is_empty(),
        "{} faults\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// The forms whose page files 80 and 80 letters of an address and drops the rest.
const ADDRESS_OF_160: [&str; 7] = [
    "1600PT", "1600VT", "1707", "2200C", "2200M", "2200P", "2552",
];

/// What Check says of the length of a text on every form of a filer with these texts.
fn too_long(name: &str, address: &str, business: &str) -> BTreeMap<&'static str, Vec<String>> {
    use_ephemeral_database();
    clear_trigger_records();
    install_profile_with(name, address, business);
    let mut said = BTreeMap::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        // The certificate has its own withholding agent and payee.
        if code == "2307" {
            continue;
        }
        let mut draft = open(code, page_period_of(code))["draft"].clone();
        let errors = evaluate_here(kind, &mut draft, &BTreeSet::new())
            .expect("a checked return")
            .1;
        let of_length: Vec<String> = (errors.as_array().into_iter().flatten())
            .map(|error| error["message"].as_str().expect("a sentence").to_string())
            .filter(|message| {
                ["at most", "exceeds", "-character", "shorten"]
                    .iter()
                    .any(|words| message.contains(words))
            })
            .collect();
        said.insert(code, of_length);
    }
    said
}

/// A name of 230 letters, an address of 300 and a line of business of 200 pass Check on
/// every form; an address of 161 does not where BIR's page drops what comes after 160.
#[test]
fn check_takes_the_long_texts_of_the_profile_but_where_the_file_drops_letters() {
    if crate::test_isolation::isolate() {
        return;
    }
    let letters = |length: usize| "A".repeat(length);
    let short = too_long(
        "Example Trading Corp",
        "1 Example Street",
        "Wholesale trading",
    );
    let added = |name: usize, address: usize, business: usize| -> Vec<(&'static str, String)> {
        too_long(&letters(name), &letters(address), &letters(business))
            .into_iter()
            .flat_map(|(code, said)| said.into_iter().map(move |one| (code, one)))
            .filter(|(code, one)| !short[code].contains(one))
            .collect()
    };
    assert_eq!(added(230, 160, 200), [], "an address of 160");
    for length in [161, 300] {
        let said = added(230, length, 200);
        let forms: Vec<&str> = said.iter().map(|(code, _)| *code).collect();
        assert_eq!(forms, ADDRESS_OF_160, "an address of {length}: {said:?}");
        for (code, message) in &said {
            assert!(
                message.contains("ddress") || message.contains("160"),
                "{code}: {message}"
            );
        }
    }
}
