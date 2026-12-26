//! The registered name and address of the tax profile go into the filed file as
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
fn a_name_and_address_of_the_profile_are_filed_as_birs_page_files_them() {
    if crate::test_isolation::isolate() {
        return;
    }
    let bir: Value =
        serde_json::from_str(include_str!("fixtures/long_profile.jsdom.json")).unwrap();
    let forms = bir["forms"].as_object().unwrap();
    let mut faults = Vec::new();
    let (mut same, mut whole) = (0, BTreeSet::new());
    for (case, text) in bir["cases"].as_object().unwrap() {
        let [name, address] = ["name", "address"].map(|key| text[key].as_str().unwrap());
        use_ephemeral_database();
        clear_trigger_records();
        install_profile_of(name, address);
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
            let filed = page.filed();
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
