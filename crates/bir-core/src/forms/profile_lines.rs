//! A registered name or address the official page shows over several lines is
//! one text from the tax profile.
//!
//! BIR's page fills the lines itself (`loadBGData`: 100 characters a line on
//! 1702RT and 1601C, all of it on line 1 of 1702MX) and keeps every line after
//! the first disabled. So the draft keeps the whole text on line 1, nobody
//! types in a later line, and the filed file is cut as the page cuts it.

/// The characters `loadBGData` puts on a line (`substring(0, 100)`).
const LINE: usize = 100;

/// Keep the whole text on `first` and nothing on the later lines. A first line
/// cut at [`LINE`] goes on in them, as in a file saved by BIR's own program;
/// any other text there is not the profile's and goes.
pub(crate) fn keep_one<'a>(first: &mut String, later: impl IntoIterator<Item = &'a mut String>) {
    let mut cut = first.chars().count() == LINE;
    for line in later {
        let line = std::mem::take(line);
        if cut {
            first.push_str(&line);
            cut = line.chars().count() == LINE;
        }
    }
}

/// Whether `text` is the whole text the tax profile gave the draft field
/// `path` (`profile_baseline`) and the filer did not edit its box `key` on
/// this return (`profile_edits`): the page lays a text typed in the one box
/// over the lines, so only then is a later line not part of it.
pub(crate) fn is_the_profiles(
    baseline: &std::collections::BTreeMap<String, serde_json::Value>,
    edits: &[String],
    key: &str,
    path: &str,
    text: &str,
) -> bool {
    !text.trim().is_empty()
        && !edits.iter().any(|edit| edit == key)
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

    #[test]
    fn other_text_on_a_later_line_goes_and_a_return_that_holds_it_files_it() {
        assert_eq!(
            kept(["ACME, INC.", "ANOTHER NAME", ""]),
            ["ACME, INC.", "", ""]
        );
        assert_eq!(kept(["", "ANOTHER NAME", "X"]), ["", "", ""]);
        assert_eq!(
            filed(["ACME, INC.", "ANOTHER NAME", ""]),
            ["ACME, INC.", "ANOTHER NAME", ""]
        );
    }
}
