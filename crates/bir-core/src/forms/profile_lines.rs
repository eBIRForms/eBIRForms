//! A registered name or address the official page shows over several lines is
//! one text from the tax profile.
//!
//! BIR's page fills the lines itself (`loadBGData`: 100 characters a line on
//! 1702RT and 1601C, all of it on line 1 of 1702MX) and keeps every line after
//! the first disabled. So the draft keeps the whole text on line 1, nobody
//! types in a later line, and the filed file is cut as the page cuts it.

/// The characters `loadBGData` puts on a line (`substring(0, 100)`).
const LINE: usize = 100;

/// Where a page cuts the tax profile's address for its next box.
#[derive(Clone, Copy)]
enum Cut {
    /// After so many characters of the text as the profile file holds it,
    /// `escape()`d: a letter counts one, a space or a comma three (`%20`).
    Escaped(usize),
    /// After so many letters of the text itself.
    Letters(usize),
}

/// The address boxes `loadBGData` fills on a form's page.
struct AddressBoxes {
    forms: &'static [&'static str],
    cut: Cut,
    /// The last box takes all that is left. Where it does not, it ends at the
    /// cut like the others, and Check refuses a longer address.
    rest: bool,
}

/// Every form whose address goes over two or three boxes. A form that is not
/// here has one box, which takes the address whole.
const ADDRESS_BOXES: &[AddressBoxes] = &[
    AddressBoxes {
        forms: &[
            "1601C", "1601FQ", "1603Q", "1701", "1701A", "1701Q", "1800", "2000", "2000OT",
        ],
        cut: Cut::Escaped(100),
        rest: true,
    },
    AddressBoxes {
        forms: &["0619E", "0619F", "1601EQ", "1700"],
        cut: Cut::Escaped(127),
        rest: true,
    },
    AddressBoxes {
        forms: &["1604E"],
        cut: Cut::Escaped(130),
        rest: true,
    },
    AddressBoxes {
        forms: &[
            "1600PT", "1600VT", "1707", "2200C", "2200M", "2200P", "2552",
        ],
        cut: Cut::Letters(80),
        rest: false,
    },
    AddressBoxes {
        forms: &["1702EX"],
        cut: Cut::Letters(80),
        rest: true,
    },
];

/// `text` up to the cut, and what comes after it. A cut inside an escape
/// (`%2|0`), where BIR's page writes the two pieces into its boxes, is made
/// before that character: the boxes put end to end are always the address.
fn cut_at(text: &str, cut: Cut) -> (&str, &str) {
    let (most, escaped) = match cut {
        Cut::Escaped(most) => (most, true),
        Cut::Letters(most) => (most, false),
    };
    let mut used = 0;
    for (at, letter) in text.char_indices() {
        used += if escaped {
            crate::official_xml::js_escape(letter.encode_utf8(&mut [0; 4])).len()
        } else {
            1
        };
        if used > most {
            return text.split_at(at);
        }
    }
    (text, "")
}

/// The address boxes of the filed file, cut where the form's page cuts them.
/// The return keeps the address whole; only the file has it in pieces.
pub(crate) fn address_boxes<const N: usize>(form_code: &str, address: &str) -> [String; N] {
    let boxes = ADDRESS_BOXES
        .iter()
        .find(|boxes| boxes.forms.contains(&form_code))
        .expect("a form with more than one address box");
    let mut left = address;
    std::array::from_fn(|index| {
        let (piece, after) = if boxes.rest && index + 1 == N {
            (left, "")
        } else {
            cut_at(left, boxes.cut)
        };
        left = after;
        piece.to_string()
    })
}

/// The one address the boxes of a filed return hold: end to end where the page
/// cut it, else with a space between them. An escape the page cut in two
/// (`...,%` and `20BARANGAY`) is its character again.
pub(crate) fn one_address(form_code: &str, first: &str, later: &[&str]) -> String {
    let cut = ADDRESS_BOXES
        .iter()
        .find(|boxes| boxes.forms.contains(&form_code))
        .map_or(Cut::Letters(LINE), |boxes| boxes.cut);
    let mut address = first.to_string();
    let mut last = first;
    for line in later.iter().filter(|line| !line.trim().is_empty()) {
        let whole = format!("{last}{line}");
        if let Some((kept, rest)) = mended(last, &whole, cut) {
            address.truncate(address.len() - last.len() + kept);
            address.push_str(&rest);
        } else {
            let of_page = cut_at(&whole, cut).0 == last;
            if !of_page && !address.is_empty() && !address.ends_with(char::is_whitespace) {
                address.push(' ');
            }
            address.push_str(line);
        }
        last = line;
    }
    address
}

/// Where the page cut `whole` after `first` and inside an escape: how much of
/// `first` is text, and what follows it with that escape as its character.
fn mended(first: &str, whole: &str, cut: Cut) -> Option<(usize, String)> {
    let kept = first.rfind('%').filter(|at| first.len() - at < 3)?;
    let escape = whole.get(kept..kept + 3)?;
    let rest = crate::official_xml::js_unescape(escape)? + &whole[kept + 3..];
    let text = format!("{}{rest}", &first[..kept]);
    (matches!(cut, Cut::Escaped(_)) && cut_at(&text, cut).0.len() == kept).then_some((kept, rest))
}

/// The registered address in a file of BIR's program, from every box its form
/// has for it. `identity` is the form as the file's name has it (`1601Cv2018`).
pub(crate) fn address_in_file(
    identity: &str,
    fields: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    let code = identity.split_once('v').map_or(identity, |(code, _)| code);
    let of_file = |name: &str| {
        fields
            .iter()
            .find(|(key, _)| {
                (key.rsplit(':').next()).is_some_and(|field| field.eq_ignore_ascii_case(name))
            })
            .map(|(_, value)| value.as_str())
    };
    let (first, later) = FILED_ADDRESS
        .iter()
        .find_map(|(first, later)| Some((of_file(first)?, later)))?;
    let later: Vec<&str> = later.iter().filter_map(|name| of_file(name)).collect();
    Some(one_address(code, first, &later))
}

/// The boxes a filed return has for the registered address: the first, then
/// the later ones.
const FILED_ADDRESS: &[(&str, &[&str])] = &[
    ("txtAddress", &["txtAddress2"]),
    ("txtPg1I8Address", &["txtPg1I8Address2"]),
    ("txtPg1I9Address", &["txtPg1I9Address2"]),
    ("txtRegAddress", &["txtRegAddress2"]),
    ("ProfileAddress1", &["ProfileAddress2"]),
    (
        "txtPg1Pt1I7RegisteredAddress",
        &["txtPg1Pt1I7RegisteredAddress2"],
    ),
    (
        "txtPg1Pt1I8RegisteredAddress",
        &["txtPg1Pt1I8RegisteredAddress2"],
    ),
    (
        "txtPg1Pt1I9RegisteredAddress",
        &[
            "txtPg1Pt1I9RegisteredAddress2",
            "txtPg1Pt1I9RegisteredAddress3",
        ],
    ),
    (
        "txtPg1Pt1I10RegisteredAddress",
        &[
            "txtPg1Pt1I10RegisteredAddress2",
            "txtPg1Pt1I10RegisteredAddress3",
        ],
    ),
    (
        "txtPg1Pt1I9Address1",
        &["txtPg1Pt1I9Address2", "txtPg1Pt1I9Address3"],
    ),
];

/// The name the later pages show (`loadBGData`, `split(',')[0]`): the part
/// before the first comma, which of a person's name is the last name.
pub(crate) fn later_page_name(name: &str) -> &str {
    name.split_once(',').map_or(name, |(last, _)| last)
}

/// Empty the later lines of a text `first` already holds whole.
pub(crate) fn clear<'a>(later: impl IntoIterator<Item = &'a mut String>) {
    for line in later {
        line.clear();
    }
}

/// Put the later lines on `first`, a space between them, as the one text the
/// filer typed over the lines. `stored` is the line list's own first entry: a
/// text that starts with it and every later line was joined when its file was
/// read, and takes them no second time, whatever was typed after them.
pub(crate) fn join<'a>(
    first: &mut String,
    stored: &str,
    later: impl IntoIterator<Item = &'a mut String>,
) {
    let rest = later
        .into_iter()
        .map(std::mem::take)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.trim().to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let letters = |text: &str| text.split_whitespace().collect::<String>().to_uppercase();
    if rest.is_empty() || letters(first).starts_with(&(letters(stored) + &letters(&rest))) {
        return;
    }
    first.truncate(first.trim_end().len());
    if !first.is_empty() {
        first.push(' ');
    }
    first.push_str(&rest);
}

/// Whether the filer typed one of the boxes `keys` on this return
/// (`profile_edits`).
pub(crate) fn typed(edits: &[String], keys: &[&str]) -> bool {
    edits.iter().any(|edit| keys.contains(&edit.as_str()))
}

/// Put the later lines on `first` as the one text they were cut from: a space
/// between two lines unless there is one. A line of [`LINE`] characters, as
/// they are or `escape()`d, is BIR's program's own cut, wherever it falls, and
/// takes no space; lines the
/// filer `typed` end between two words and always take one. Only for a first
/// line that is not already the profile's whole text.
pub(crate) fn keep_one<'a>(
    first: &mut String,
    typed: bool,
    later: impl IntoIterator<Item = &'a mut String>,
) {
    let hundred = |line: &str| !typed && line.chars().count() == LINE;
    let mut cut = hundred(first);
    for line in later {
        let line = std::mem::take(line);
        let escaped = cut_at(&format!("{first}{line}"), Cut::Escaped(LINE)).0 == first;
        cut |= !typed && escaped;
        if line.trim().is_empty() {
            continue;
        }
        if !cut && !first.is_empty() && !first.ends_with(char::is_whitespace) {
            first.push(' ');
        }
        first.push_str(&line);
        cut = hundred(&line);
    }
}

/// Put every name and address of a stored return on its first line, whole, in
/// the draft's JSON. The page does so when it opens a Draft that does not yet
/// say what the profile gave it (an amended copy, an imported file): the text
/// under the first line was filed or typed, and none of it goes. Reading a file
/// keeps its lines as they are.
pub fn one_text(form_code: &str, draft: &mut serde_json::Value) {
    use serde_json::Value;
    type Join = fn(&mut String, &str, bool, &mut [String]);
    let cut: Join = |first, _, typed, later| keep_one(first, typed, later);
    let whole: Join = |first, stored, _, later| join(first, stored, later);
    // The page's boxes, the text's field, the line list's first entry, the
    // later lines.
    type Text<'a> = (&'a [&'a str], &'a str, &'a str, &'a [&'a str], Join);
    let texts: &[Text] = match form_code {
        "1702RT" => &[
            (
                NAME_1702RT,
                "/registered_name_lines/0",
                "/registered_name_lines/0",
                &["/registered_name_lines/1", "/registered_name_lines/2"],
                cut,
            ),
            (
                ADDRESS_1702RT,
                "/registered_address_lines/0",
                "/registered_address_lines/0",
                &["/registered_address_lines/1", "/registered_address_lines/2"],
                cut,
            ),
        ],
        "1702MX" => &[
            (
                NAME_1702MX,
                "/taxpayer_name",
                "/registered_name_lines/0",
                &["/registered_name_lines/1", "/registered_name_lines/2"],
                whole,
            ),
            (
                ADDRESS_1702MX,
                "/registered_address",
                "/registered_address_lines/0",
                &["/registered_address_lines/1", "/registered_address_lines/2"],
                whole,
            ),
        ],
        "1601C" => &[(
            ADDRESS_1601C,
            "/registered_address",
            "/registered_address",
            &["/registered_address_2"],
            cut,
        )],
        _ => &[],
    };
    let read = |draft: &Value, path: &str| {
        draft
            .pointer(path)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let edits: Vec<String> = ["/profile_edits", "/lifecycle/profile_edits"]
        .iter()
        .filter_map(|path| draft.pointer(path)?.as_array())
        .flatten()
        .filter_map(|edit| edit.as_str().map(str::to_string))
        .collect();
    for (keys, first, stored, later, join) in texts {
        let mut lines: Vec<String> = later.iter().map(|path| read(draft, path)).collect();
        if lines.iter().all(|line| line.trim().is_empty()) {
            continue;
        }
        let mut text = read(draft, first);
        join(
            &mut text,
            &read(draft, stored),
            typed(&edits, keys),
            &mut lines,
        );
        for (path, value) in std::iter::once((first, text)).chain(later.iter().zip(lines)) {
            if let Some(slot) = draft.pointer_mut(path) {
                *slot = Value::String(value);
            }
        }
    }
}

/// The boxes one name or address was typed over.
pub(crate) const NAME_1702RT: &[&str] = &[
    "frm1702RT:txtPg1Pt1I8Name1",
    "frm1702RT:txtPg1Pt1I8Name2",
    "frm1702RT:txtPg1Pt1I8Name3",
];
pub(crate) const ADDRESS_1702RT: &[&str] = &[
    "frm1702RT:txtPg1Pt1I9Address1",
    "frm1702RT:txtPg1Pt1I9Address2",
    "frm1702RT:txtPg1Pt1I9Address3",
];
pub(crate) const NAME_1702MX: &[&str] = &[
    "frm1702MX:txtPg1Pt1I9RegisteredName",
    "frm1702MX:txtPg1Pt1I9RegisteredName2",
    "frm1702MX:txtPg1Pt1I9RegisteredName3",
];
pub(crate) const ADDRESS_1702MX: &[&str] = &[
    "frm1702MX:txtPg1Pt1I10RegisteredAddress",
    "frm1702MX:txtPg1Pt1I10RegisteredAddress2",
    "frm1702MX:txtPg1Pt1I10RegisteredAddress3",
];
pub(crate) const ADDRESS_1601C: &[&str] = &["frm1601c:txtAddress", "frm1601c:txtAddress2"];

/// Whether `text` is the whole text the tax profile gave the draft field
/// `path` (`profile_baseline`) and the filer edited none of its boxes
/// `keys` on this return (`profile_edits`): only then is a later line not
/// part of it.
pub(crate) fn is_the_profiles(
    baseline: &std::collections::BTreeMap<String, serde_json::Value>,
    edits: &[String],
    keys: &[&str],
    path: &str,
    text: &str,
) -> bool {
    !text.trim().is_empty()
        && !typed(edits, keys)
        && baseline.get(path).and_then(serde_json::Value::as_str) == Some(text)
}

/// The lines as they are filed: a text kept whole on line 1 is cut every
/// [`LINE`] characters, the last line taking the rest. Lines a return already
/// holds are filed as they are.
pub(crate) fn filed<const N: usize>(lines: [&str; N]) -> [String; N] {
    if lines[1..].iter().any(|line| !line.trim().is_empty()) {
        return lines.map(str::to_string);
    }
    let mut rest = lines[0];
    std::array::from_fn(|index| {
        let end = rest
            .char_indices()
            .nth(LINE)
            .filter(|_| index + 1 < N)
            .map_or(rest.len(), |(at, _)| at);
        let (line, after) = rest.split_at(end);
        rest = after;
        line.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(lines: [&str; 3]) -> [String; 3] {
        let [mut first, mut second, mut third] = lines.map(str::to_string);
        keep_one(&mut first, false, [&mut second, &mut third]);
        [first, second, third]
    }

    /// The cut falls after 100 characters escape()d, a space counting three; one
    /// that would fall inside `%20` is made before the space.
    #[test]
    fn an_address_is_cut_where_the_page_cuts_it_and_read_back_whole() {
        for (before, cut) in [(97, 98), (98, 98), (99, 99), (100, 100)] {
            let address = format!("{} MAKATI CITY", "A".repeat(before));
            let [one, two] = address_boxes("2000", &address);
            assert_eq!(format!("{one}{two}"), address);
            assert_eq!(one.len(), cut, "{before} letters before the space");
            assert_eq!(one_address("2000", &one, &[&two]), address);
            let (mut first, mut second) = (one, two);
            keep_one(&mut first, false, [&mut second]);
            assert_eq!(first, address);
        }
        // Two lines nobody's page cut are two words.
        assert_eq!(
            one_address("1701Q", "12 MABINI ST", &["MAKATI"]),
            "12 MABINI ST MAKATI"
        );
        assert_eq!(one_address("1701Q", "12 MABINI ST", &[""]), "12 MABINI ST");
        // Two boxes of 80 letters hold 160.
        let [one, two] = address_boxes("2552", &"B".repeat(170));
        assert_eq!([one.len(), two.len()], [80, 80]);
    }

    /// The files of BIR's own pages (jsdom) for addresses of 30 to 300 letters:
    /// every form with more than one address box, the cut inside `%20` too.
    #[test]
    fn an_address_in_a_file_of_birs_program_is_read_from_every_box() {
        let bir: serde_json::Value = serde_json::from_str(include_str!(
            "../../../bir-app-api/src/screen_form_module/tests/fixtures/long_profile.jsdom.json"
        ))
        .unwrap();
        let (mut forms, mut pieces, mut broken) = (std::collections::BTreeSet::new(), 0, 0);
        for (form, cases) in bir["forms"].as_object().unwrap() {
            let code = form.split_once("-v").unwrap().0.to_uppercase();
            for (case, boxes) in cases.as_object().unwrap() {
                let fields: std::collections::BTreeMap<String, String> =
                    serde_json::from_value(boxes.clone()).unwrap();
                let address = bir["cases"][case]["address"].as_str().unwrap();
                let two =
                    |(key, text): (&String, &String)| key.contains("Address2") && !text.is_empty();
                if !fields.iter().any(two) {
                    continue;
                }
                let rule = ADDRESS_BOXES
                    .iter()
                    .find(|a| a.forms.contains(&code.as_str()));
                let most = if rule.is_some_and(|rule| !rule.rest) {
                    160
                } else {
                    300
                };
                let filed: String = address.chars().take(most).collect();
                let read = address_in_file(&format!("{code}v2018"), &fields);
                assert_eq!(read.as_deref(), Some(filed.as_str()), "{code} {case}");
                broken += usize::from(
                    fields
                        .values()
                        .any(|text| text.ends_with('%') || text.ends_with("%2")),
                );
                pieces += 1;
                forms.insert(code.clone());
            }
        }
        assert_eq!(forms.len(), 23, "{forms:?}");
        assert!(pieces > 300 && broken > 20, "{pieces} {broken}");
    }

    #[test]
    fn a_later_page_shows_the_name_before_its_first_comma() {
        assert_eq!(later_page_name("DELA CRUZ, JUAN, JR."), "DELA CRUZ");
        assert_eq!(
            later_page_name("EXAMPLE TRADING CORP"),
            "EXAMPLE TRADING CORP"
        );
    }

    /// A line of a hundred letters that ends a word: BIR's own cut goes on in
    /// the next line, a typed one takes a space.
    #[test]
    fn a_typed_line_of_a_hundred_letters_takes_a_space() {
        let line = format!("{} STREET", "A".repeat(93));
        assert_eq!(line.chars().count(), 100);
        for (typed, between) in [(false, ""), (true, " ")] {
            let mut first = line.clone();
            let mut later = "MAKATI CITY".to_string();
            keep_one(&mut first, typed, [&mut later]);
            assert_eq!(first, format!("{line}{between}MAKATI CITY"));
            assert_eq!(later, "");
        }
    }

    #[test]
    fn the_whole_text_stays_on_line_one_and_is_filed_a_hundred_characters_a_line() {
        let long = format!("{}{}{}", "A".repeat(100), "B".repeat(100), "C".repeat(20));
        assert_eq!(
            filed([long.as_str(), "", ""]),
            ["A".repeat(100), "B".repeat(100), "C".repeat(20)]
        );
        assert_eq!(filed(["ACME, INC.", "", ""]), ["ACME, INC.", "", ""]);
        // The last line takes the rest, whatever its length.
        assert_eq!(
            filed([long.as_str(), ""]),
            [
                "A".repeat(100),
                format!("{}{}", "B".repeat(100), "C".repeat(20))
            ]
        );
        // What BIR's own program filed over the lines is one text again.
        let [one, two, three] = filed([long.as_str(), "", ""]);
        assert_eq!(kept([&one, &two, &three]), [long.as_str(), "", ""]);
        // Letters of more than one byte are counted as letters.
        let accented = "Ñ".repeat(150);
        assert_eq!(filed([accented.as_str(), "", ""])[1], "Ñ".repeat(50));
    }

    /// A 1702MX box over its stored lines, joined.
    fn joined_over(first: &str, stored: [&str; 3]) -> [String; 3] {
        let mut first = first.to_string();
        let [stored, mut second, mut third] = stored.map(str::to_string);
        join(&mut first, &stored, [&mut second, &mut third]);
        [first, second, third]
    }

    fn joined(lines: [&str; 3]) -> [String; 3] {
        joined_over(lines[0], lines)
    }

    /// A barangay and a town of one name are two lines, and both stay.
    #[test]
    fn a_later_line_that_repeats_the_first_lines_last_words_stays() {
        assert_eq!(
            joined(["12 RIZAL ST SAN JUAN", "SAN JUAN", ""]),
            ["12 RIZAL ST SAN JUAN SAN JUAN", "", ""]
        );
        // The same lines from a file, joined when it was read.
        assert_eq!(
            joined_over(
                "12 RIZAL ST SAN JUAN SAN JUAN",
                ["12 RIZAL ST SAN JUAN", "SAN JUAN", ""]
            ),
            ["12 RIZAL ST SAN JUAN SAN JUAN", "", ""]
        );
    }

    /// Text typed after a file's joined lines does not bring them back.
    #[test]
    fn a_text_joined_from_a_file_and_added_to_takes_its_lines_once() {
        assert_eq!(
            joined_over(
                "12 MABINI ST BARANGAY UNO MAKATI CITY 1200",
                ["12 MABINI ST", "BARANGAY UNO", "MAKATI CITY"]
            ),
            ["12 MABINI ST BARANGAY UNO MAKATI CITY 1200", "", ""]
        );
    }

    #[test]
    fn lines_typed_over_are_one_text_and_a_joined_text_takes_them_once() {
        assert_eq!(
            joined(["12 MABINI ST", "BARANGAY UNO", "MAKATI CITY"]),
            ["12 MABINI ST BARANGAY UNO MAKATI CITY", "", ""]
        );
        assert_eq!(
            joined(["12 MABINI ST", "", "MAKATI "]),
            ["12 MABINI ST MAKATI", "", ""]
        );
        assert_eq!(joined(["", "BARANGAY UNO", ""]), ["BARANGAY UNO", "", ""]);
        // A file's lines, joined when it was read.
        let whole = "12 MABINI ST BARANGAY UNO MAKATI CITY";
        assert_eq!(
            joined_over(whole, ["12 MABINI ST", "BARANGAY UNO", "MAKATI CITY"]),
            [whole, "", ""]
        );
        // A hundred characters are no sign of a cut here.
        let hundred = "A".repeat(100);
        assert_eq!(
            joined([&hundred, "ANNEX", ""]),
            [format!("{hundred} ANNEX"), String::new(), String::new()]
        );
    }

    #[test]
    fn typed_lines_are_joined_and_a_return_that_holds_them_files_them() {
        // Two long words stay two words.
        let word = "X".repeat(38);
        assert_eq!(
            kept([&word, "ANNEX", ""]),
            [format!("{word} ANNEX"), String::new(), String::new()]
        );
        assert_eq!(
            kept(["12 MABINI ST ", "BARANGAY UNO ", "MAKATI"]),
            ["12 MABINI ST BARANGAY UNO MAKATI", "", ""]
        );
        assert_eq!(
            kept(["ACME, INC.", "ANOTHER NAME", ""]),
            ["ACME, INC. ANOTHER NAME", "", ""]
        );
        assert_eq!(kept(["", "ANOTHER NAME", "X"]), ["ANOTHER NAME X", "", ""]);
        assert_eq!(
            filed(["ACME, INC.", "ANOTHER NAME", ""]),
            ["ACME, INC.", "ANOTHER NAME", ""]
        );
    }
}
