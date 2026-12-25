//! The characters a printed text holds.
//!
//! The print fonts have the Latin letters and signs and little else, while a
//! name, an address or an email pasted into a return may hold any character.
//! A text from the return or from an email is brought to what the fonts have
//! before it is laid out, so any text can be drawn, printed and saved. This is
//! for the paper only: the return keeps and files what was typed.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use skrifa::charmap::Charmap;
use skrifa::{FontRef, MetadataProvider as _};

/// The accented letters of the fonts, by the accent that text from other
/// programs may hold as a character of its own after the letter.
const ACCENTED: [(char, &str, &str); 7] = [
    ('\u{300}', "AEIOUaeiou", "ÀÈÌÒÙàèìòù"),
    ('\u{301}', "AEIOUYaeiouy", "ÁÉÍÓÚÝáéíóúý"),
    ('\u{302}', "AEIOUaeiou", "ÂÊÎÔÛâêîôû"),
    ('\u{303}', "ANOano", "ÃÑÕãñõ"),
    ('\u{308}', "AEIOUYaeiouy", "ÄËÏÖÜŸäëïöüÿ"),
    ('\u{30a}', "Aa", "Åå"),
    ('\u{327}', "Cc", "Çç"),
];

/// `text` in the characters the print fonts have:
///
/// - a line break, a tab and each special space is a space;
/// - a mark nobody sees, such as a zero-width space, a soft hyphen or a
///   byte-order mark, is nothing;
/// - a letter and its accent in two characters are the one letter;
/// - a special hyphen is `-`, the peso sign `P`, and joined letters such as
///   `ﬁ` are the letters;
/// - any other character the fonts lack is the replacement mark, U+FFFD.
///
/// Every other character prints as itself, `Ñ` and `ñ` among them.
pub(crate) fn printable(text: &str) -> Cow<'_, str> {
    if text.bytes().all(|byte| matches!(byte, b' '..=b'~')) {
        return Cow::Borrowed(text);
    }
    let mut printed = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(letter) = chars.peek().and_then(|accent| accented(ch, *accent)) {
            chars.next();
            printed.push(letter);
            continue;
        }
        match ch {
            '\r' if chars.peek() == Some(&'\n') => {}
            _ if ch.is_whitespace() => printed.push(' '),
            _ if is_unseen(ch) => {}
            '\u{2010}'..='\u{2012}' => printed.push('-'),
            '\u{20b1}' => printed.push('P'),
            '\u{fb00}' => printed.push_str("ff"),
            '\u{fb01}' => printed.push_str("fi"),
            '\u{fb02}' => printed.push_str("fl"),
            '\u{fb03}' => printed.push_str("ffi"),
            '\u{fb04}' => printed.push_str("ffl"),
            _ if has_glyph(ch) => printed.push(ch),
            _ => printed.push(char::REPLACEMENT_CHARACTER),
        }
    }
    Cow::Owned(printed)
}

/// A return's values as they print; the same map when each prints as it is.
pub(crate) fn printable_fields(
    fields: &BTreeMap<String, String>,
) -> Cow<'_, BTreeMap<String, String>> {
    let changed: Vec<(String, String)> = fields
        .iter()
        .filter_map(|(key, value)| {
            let printed = printable(value);
            (printed != value.as_str()).then(|| (key.clone(), printed.into_owned()))
        })
        .collect();
    if changed.is_empty() {
        return Cow::Borrowed(fields);
    }
    let mut printed = fields.clone();
    printed.extend(changed);
    Cow::Owned(printed)
}

/// `text` in capitals, as BIR's forms print a typed text: each letter whose
/// capital the print fonts have, so `ñ` is `Ñ` as `n` is `N`.
pub(crate) fn capitals(text: &str) -> String {
    let capital = |ch: char| {
        let mut upper = ch.to_uppercase();
        match (upper.next(), upper.next()) {
            (Some(one), None) if has_glyph(one) => one,
            _ => ch,
        }
    };
    text.chars().map(capital).collect()
}

/// The one letter that `letter` with `accent` after it stands for.
fn accented(letter: char, accent: char) -> Option<char> {
    let (_, plain, whole) = ACCENTED.iter().find(|(mark, ..)| *mark == accent)?;
    let at = plain.chars().position(|ch| ch == letter)?;
    whole.chars().nth(at)
}

/// A mark that shows nothing by itself: it joins, parts, turns or picks the
/// characters beside it.
fn is_unseen(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{ad}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
        )
}

/// Whether the print fonts have `ch`. All faces hold the same characters, and
/// each has the symbols face beside it.
fn has_glyph(ch: char) -> bool {
    static FACES: LazyLock<[Charmap<'static>; 2]> = LazyLock::new(|| {
        [crate::pdf::ARIMO_NORMAL, crate::pdf::ARIMO_FALLBACK_NORMAL]
            .map(|font| FontRef::new(font).expect("a vendored font").charmap())
    });
    FACES.iter().any(|face| face.map(ch).is_some())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::pdf::{
        ARIMO_FALLBACK_ITALIC, ARIMO_FALLBACK_NORMAL, ARIMO_ITALIC, ARIMO_NORMAL, TINOS_400,
        TINOS_700,
    };

    #[test]
    fn a_pasted_text_prints_in_the_characters_the_fonts_have() {
        for (typed, printed) in [
            ("JUANA DELA CRUZ 123", "JUANA DELA CRUZ 123"),
            ("Peñafrancia Ñ é", "Peñafrancia Ñ é"),
            ("“Aling’s” – 1 — 2…", "“Aling’s” – 1 — 2…"),
            ("n\u{303} N\u{303} e\u{301}", "ñ Ñ é"),
            ("A\u{a0}B\u{202f}C\u{2009}D\u{3000}E", "A B C D E"),
            ("A\tB\nC\r\nD\rE", "A B C D E"),
            ("A\u{200b}B\u{ad}C\u{feff}D\u{200d}E\0F", "ABCDEF"),
            ("7\u{2010}8\u{2011}9", "7-8-9"),
            ("₱1,000.00", "P1,000.00"),
            ("Of\u{fb01}ce, \u{fb02}oor", "Office, floor"),
            ("A 😀 中 →", "A \u{fffd} \u{fffd} \u{fffd}"),
        ] {
            assert_eq!(printable(typed), printed, "{typed:?}");
        }
    }

    /// Whatever character a text holds, every print face has what prints for it.
    #[test]
    fn every_character_prints_in_every_face() {
        let printed: BTreeSet<char> = ('\0'..=char::MAX)
            .flat_map(|ch| {
                let one = ch.to_string();
                printable(&one).chars().collect::<Vec<_>>()
            })
            .collect();
        let charmap = |font| FontRef::new(font).expect("a vendored font").charmap();
        for (name, own, symbols) in [
            ("Arimo", ARIMO_NORMAL, ARIMO_FALLBACK_NORMAL),
            ("Arimo italic", ARIMO_ITALIC, ARIMO_FALLBACK_ITALIC),
            ("Tinos", TINOS_400, ARIMO_FALLBACK_NORMAL),
            ("Tinos bold", TINOS_700, ARIMO_FALLBACK_NORMAL),
        ] {
            let (own, symbols) = (charmap(own), charmap(symbols));
            for ch in &printed {
                assert!(
                    own.map(*ch).is_some() || symbols.map(*ch).is_some(),
                    "{name} has no {ch:?}"
                );
            }
        }
        for ch in ['Ñ', 'ñ', 'é', '’', '“', '”', '–', '—', '…', '€'] {
            assert!(printed.contains(&ch), "{ch} prints as itself");
        }
        assert!(!printed.iter().any(|ch| *ch != ' ' && ch.is_whitespace()));
    }

    /// A name or an address prints in capitals, an email as it is typed.
    #[test]
    fn typed_letters_print_in_capitals() {
        assert_eq!(
            capitals("Parañaque, Biñan, José Muñoz 1st œ"),
            "PARAÑAQUE, BIÑAN, JOSÉ MUÑOZ 1ST Œ"
        );
        // No single capital in the fonts: the letter stays.
        assert_eq!(capitals("Straße"), "STRAßE");
        let letters = ('\u{e0}'..='\u{ff}').filter(|ch| ch.is_alphabetic() && *ch != 'ß');
        for ch in letters {
            assert_eq!(capitals(&ch.to_string()), ch.to_uppercase().to_string());
        }

        let fields = BTreeMap::from(
            [
                ("frm2551Qv2018:registeredName", "Muñoz Trading"),
                ("txtEmail", "muñoz@example.test"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned())),
        );
        let sheet = crate::embedded_sheet("2551q-2018").expect("a sheet");
        let filled = crate::fill_sheet(&sheet, &fields).expect("a filled sheet");
        let drawn: Vec<String> = (filled.papers.iter().flat_map(|paper| &paper.pages))
            .flat_map(|page| &page.cells)
            .map(|cell| cell.runs.iter().map(|run| run.text.text.as_str()).collect())
            .collect();
        for text in ["MUÑOZ TRADING", "muñoz@example.test"] {
            assert!(
                drawn.iter().any(|cell| cell.contains(text)),
                "{text}: {drawn:?}"
            );
        }
    }

    #[test]
    fn plain_values_are_not_copied() {
        let fields = BTreeMap::from([("a".to_owned(), "Peñafrancia 1".to_owned())]);
        assert!(matches!(printable_fields(&fields), Cow::Borrowed(_)));
        let fields = BTreeMap::from([("a".to_owned(), "1\t2".to_owned())]);
        assert_eq!(printable_fields(&fields)["a"], "1 2");
    }
}
