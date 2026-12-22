//! A registered name or address the official page shows over several lines is
//! one text from the tax profile.
//!
//! BIR's page fills the lines itself (`loadBGData`: 100 characters a line on
//! 1702RT and 1601C, all of it on line 1 of 1702MX) and keeps every line after
//! the first disabled. So the draft keeps the whole text on line 1, nobody
//! types in a later line, and the filed file is cut as the page cuts it.

/// The characters `loadBGData` puts on a line (`substring(0, 100)`).
const LINE: usize = 100;
/// The boxes of the shortest line an address stands on. The page breaks a
/// typed text at a space, and inside a word only when the word is longer than
/// its line.
const SHORTEST_LINE: usize = 30;

/// Whether the page or BIR's program cut `line` inside a word, so the next line
/// goes on with nothing between them.
fn cut_inside_a_word(line: &str) -> bool {
    line.chars().count() == LINE
        || line
            .rsplit(char::is_whitespace)
            .next()
            .is_some_and(|word| word.chars().count() >= SHORTEST_LINE)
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

/// Put the later lines on `first` as the one text they were cut from: a space
/// between two lines unless there is one, and nothing where the cut is inside
/// a word ([`cut_inside_a_word`]). Only for a first line that is not already
/// the profile's whole text.
pub(crate) fn keep_one<'a>(first: &mut String, later: impl IntoIterator<Item = &'a mut String>) {
    let mut cut = cut_inside_a_word(first);
    for line in later {
        let line = std::mem::take(line);
        if line.trim().is_empty() {
            continue;
        }
        if !cut && !first.is_empty() && !first.ends_with(char::is_whitespace) {
            first.push(' ');
        }
        first.push_str(&line);
        cut = cut_inside_a_word(&line);
    }
}

/// Put every name and address of a stored return on its first line, whole, in
/// the draft's JSON. The page does so when it opens a Draft that does not yet
/// say what the profile gave it (an amended copy, an imported file): the text
/// under the first line was filed or typed, and none of it goes. Reading a file
/// keeps its lines as they are.
pub fn one_text(form_code: &str, draft: &mut serde_json::Value) {
    use serde_json::Value;
    type Join = fn(&mut String, &str, &mut [String]);
    let cut: Join = |first, _, later| keep_one(first, later);
    let whole: Join = |first, stored, later| join(first, stored, later);
    // The box, the line list's first entry, the later lines.
    let texts: &[(&str, &str, &[&str], Join)] = match form_code {
        "1702RT" => &[
            (
                "/registered_name_lines/0",
                "/registered_name_lines/0",
                &["/registered_name_lines/1", "/registered_name_lines/2"],
                cut,
            ),
            (
                "/registered_address_lines/0",
                "/registered_address_lines/0",
                &["/registered_address_lines/1", "/registered_address_lines/2"],
                cut,
            ),
        ],
        "1702MX" => &[
            (
                "/taxpayer_name",
                "/registered_name_lines/0",
                &["/registered_name_lines/1", "/registered_name_lines/2"],
                whole,
            ),
            (
                "/registered_address",
                "/registered_address_lines/0",
                &["/registered_address_lines/1", "/registered_address_lines/2"],
                whole,
            ),
        ],
        "1601C" => &[(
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
    for (first, stored, later, join) in texts {
        let mut lines: Vec<String> = later.iter().map(|path| read(draft, path)).collect();
        if lines.iter().all(|line| line.trim().is_empty()) {
            continue;
        }
        let mut text = read(draft, first);
        join(&mut text, &read(draft, stored), &mut lines);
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
        && !edits.iter().any(|edit| keys.contains(&edit.as_str()))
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
        keep_one(&mut first, [&mut second, &mut third]);
        [first, second, third]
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
        // A word longer than its line, cut at the line's last box.
        let word = "X".repeat(38);
        assert_eq!(
            kept(["1 EXAMPLE ST ", &word, "X"]),
            [
                format!("1 EXAMPLE ST {word}X"),
                String::new(),
                String::new()
            ]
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
