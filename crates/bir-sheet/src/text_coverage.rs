// The printable alphabet the sheet font stack must cover.
//
// This is derived from the input rules and print transforms, not from sample
// values (see `crates/bir-core/src/forms/official_inputs.rs`, the form
// validators beside it, and `crates/bir-core/src/forms/print_map.rs`): TINs
// are ASCII digits and dashes; amounts print as ASCII digits,
// commas, decimal points, signs and parentheses; the official email pattern is
// ASCII alphanumerics plus `. _ % + - @`; the name/address validators use ASCII
// alphanumerics plus spaces and `. , # @ ' ( ) _ -`; other typed-code rules use
// ASCII alphanumerics and ASCII separators. Some stored taxpayer names carry
// Latin-1 letters such as Ñ, and fixed print labels use typographic dashes.
// `print_value_alphabet` is the conservative closure of those rules: printable
// ASCII, printable Latin-1, the punctuation the print transforms and frozen
// value labels emit, and the uppercase expansion of that alphabet. Newlines are
// layout controls rather than glyphs and are handled by line splitting before
// painting.

use std::collections::BTreeSet;

pub(crate) fn print_value_alphabet() -> BTreeSet<char> {
    let mut alphabet: BTreeSet<char> = (0x20u32..=0x7e)
        .chain(0xa0..=0xff)
        .map(|codepoint| char::from_u32(codepoint).expect("Latin-1 scalar"))
        .collect();
    alphabet.extend(['–', '—', '‘', '’', '“', '”', '…', '•']);
    for ch in alphabet.iter().copied().collect::<Vec<_>>() {
        alphabet.extend(ch.to_uppercase());
    }
    alphabet
}

/// Collect every character of sheet JSON fields named `text`. Sheet captions,
/// flow templates and static runs all use that key; validating the recursive
/// shape keeps generated continuation text under the same coverage rule.
pub(crate) fn collect_json_text_codepoints(
    value: &serde_json::Value,
    codepoints: &mut BTreeSet<char>,
) {
    match value {
        serde_json::Value::Object(object) => {
            for (key, child) in object {
                if key == "text" && let Some(text) = child.as_str() {
                    codepoints.extend(text.chars());
                }
                collect_json_text_codepoints(child, codepoints);
            }
        }
        serde_json::Value::Array(array) => {
            for child in array {
                collect_json_text_codepoints(child, codepoints);
            }
        }
        _ => {}
    }
}
