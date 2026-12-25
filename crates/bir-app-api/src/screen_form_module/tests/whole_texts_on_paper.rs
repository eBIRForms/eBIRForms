//! Every text a filer types is whole on the paper.
//!
//! On all 44 forms each box of the page that takes a text gets the longest one
//! it takes: as many letters as the official form allows or as the page names,
//! and [`LONG`] letters where neither sets a length. The text goes the app's
//! own way, from the page into the return and from the return to the sheet,
//! and every letter of it must stand there: in one box, or one after the other
//! over the lines of one item. So must the texts of the tax profile, which has
//! no such limits. Letters are compared without the spaces between them; where
//! two boxes are the lines of one item, the words are compared as well, with the
//! space between the lines.
//!
//! The boxes get their texts all on one return, a row of a table once the row
//! over it has some, and the others once the page has the answers that open
//! them. The boxes left out are the ones that take no text
//! ([`TAKES_NO_TEXT`]), the ones the form's sheet names with a reason
//! (`not_joined`: BIR's paper has no box for them) and [`LEFT_OUT`].
//!
//! The same boxes are asked once more with a text as a paste brings it: every
//! second character is one of [`PASTED`]. Its letters are on the paper all the
//! same, and the pages make a PDF.

use std::collections::VecDeque;

use super::*;

/// The letters typed into a box whose length neither the official form nor the
/// page sets.
const LONG: usize = 120;

/// 1707's paper has the filer's name only in the header of page 2, on one line: the letters typed there.
const ONE_LINE: (&str, usize) = ("frm1707:ProfileName", 60);

/// What a paste brings along: signs and letters the print fonts have, spaces
/// and marks nobody sees, line breaks, and characters no print font has.
const PASTED: [char; 20] = [
    '\u{4e2d}',
    '\u{f1}',
    '\u{1f600}',
    '\u{2019}',
    '\u{20b1}',
    '\u{201c}',
    '\u{a0}',
    '\u{201d}',
    '\n',
    '\u{2013}',
    '\u{202f}',
    '\u{2014}',
    '\u{200b}',
    '\u{2026}',
    '\u{ad}',
    '\u{e9}',
    '\u{feff}',
    '\t',
    '\u{2009}',
    '\u{d1}',
];

/// Those of them that the paper has another sign or none for. (A line break is
/// one too, but a text over several lines holds its own.)
const NOT_DRAWN: [char; 10] = [
    '\u{4e2d}',
    '\u{1f600}',
    '\u{20b1}',
    '\u{a0}',
    '\u{202f}',
    '\u{200b}',
    '\u{ad}',
    '\u{feff}',
    '\t',
    '\u{2009}',
];

/// What the page says of a box that takes no text from the filer, whatever the
/// other boxes hold: the app works its value out, or it takes a date or a row
/// past the last one.
const TAKES_NO_TEXT: &[&str] = &[
    "derived by the app",
    "written by the app",
    "computed by BIR's own formulas",
    "shut on the official page",
    "not typed here: enter it in the Schedule",
    "not written by this app's field map",
    "The rate follows the ATC",
    "Enter the month as MM/YYYY",
    "Type the date as MM/DD/YYYY",
    "This schedule takes up to",
];

/// Boxes that take a text the test does not look for: the form, the start of
/// the box's key and why.
const LEFT_OUT: &[(&str, &str, &str)] = &[
    (
        "0619E",
        "frm0619E:txtDueYear",
        "the year of the due date, worked out from the month",
    ),
    (
        "0619F",
        "frm0619F:txtDueYear",
        "the year of the due date, worked out from the month",
    ),
];

/// Answers that open boxes only together, in the order the page asks for them.
pub(super) const OPENED_TOGETHER: &[(&str, &[(&str, &str)])] = &[
    (
        "1700",
        &[
            ("frm1700:rdoPg1I15CivilStatusM", "true"),
            ("frm1700:rdoPg1I16SpouseHasIncomeY", "true"),
            ("frm1700:rdoPg1I17FilingStatusJ", "true"),
        ],
    ),
    (
        "1701",
        &[
            ("frm1701:rdoPg1I16CivilStatusM", "true"),
            ("frm1701:rdoPg1I17SpouseIncomeYes", "true"),
            ("frm1701:rdoPg1I18FilingStatusJ", "true"),
        ],
    ),
    (
        "1701A",
        &[
            ("frm1701A:optCivilStatus_2", "true"),
            ("frm1701A:optSpouseIncome_1", "true"),
            ("frm1701A:optFilingStatus_1", "true"),
        ],
    ),
    (
        "1701MS",
        &[
            ("frm1701MS:civilStatus", "Married"),
            ("frm1701MS:txtIfMarriedJointlyNo5", "true"),
            ("frm1701MS:txtTaxpayerNo11b1", "true"),
            ("frm1701MS:txtTaxpayerNo12e1", "true"),
        ],
    ),
    (
        "1701Q",
        &[
            ("frm1701q:optType_1", "true"),
            (rows_income_q::CIVIL_STATUS, "Married"),
            ("frm1701q:optSpouseType_1", "true"),
            ("frm1701q:optSpouseATC_5", "true"),
        ],
    ),
    ("2552", &[("frm2552:rdoPg1I11TransactionSecondary", "true")]),
];

/// What a tax profile holds that a form's paper has no box for.
const NOT_ON_PAPER: &[(&str, &[&str])] = &[
    ("registered_address", &["1701MS", "1707"]),
    ("phone", &["1600WP", "1606", "1701Q", "1706", "1707"]),
    (
        "email",
        &["0605", "1600WP", "1606", "1706", "1707", "2550M", "2553"],
    ),
    // Page 1 of 1707 names the seller and the buyer; the filer's name repeats in the header of page 2, on one line.
    ("full_name", &["1707"]),
];
/// The forms whose paper asks for the line of business.
const WITH_LINE_OF_BUSINESS: &[&str] = &["0605", "2200S", "2550M", "2553"];

/// Letters that only the box `number` of a form gets: words of four to nine
/// letters, so a line can end between them, `length` with the spaces.
pub(super) fn words(number: usize, length: usize) -> String {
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

/// Digits that only the box `number` gets, none of them a zero.
pub(super) fn digits(number: usize, length: usize) -> String {
    words(number, 2 * length + 8)
        .bytes()
        .filter(u8::is_ascii_uppercase)
        .map(|letter| char::from(b'1' + letter % 9))
        .take(length)
        .collect()
}

/// An address of letters no form prints itself.
fn email(number: usize, length: usize) -> String {
    let packed = words(number, 90).replace(' ', "").to_ascii_lowercase();
    let at = "@quvxyz.ph";
    let name = length.saturating_sub(at.len()).clamp(1, 64);
    format!("{}{at}", &packed[..name])
}

/// `text` in small letters with one of [`PASTED`] for every second character, the
/// first of them one that no font has, the others from another one on for each box.
fn pasted(number: usize, text: &str) -> String {
    let mut odd = (PASTED[..1].iter()).chain(PASTED[1..].iter().cycle().skip(number));
    (text.chars().enumerate())
        .map(|(at, letter)| {
            let letter = letter.to_ascii_lowercase();
            if at % 2 == 1 {
                odd.next().copied().unwrap_or(letter)
            } else {
                letter
            }
        })
        .collect()
}

/// A box of a form's page that takes a text.
pub(super) struct TextBox<'a> {
    pub(super) key: &'a str,
    field: &'a Value,
    number: usize,
    /// Whether its text comes from a paste, with [`PASTED`] in it.
    pasted: bool,
}

impl TextBox<'_> {
    /// What to type for a text of `length`: letters, or digits in a box that takes no letter;
    /// for a pasted text, first the one with [`PASTED`] in it.
    fn texts(&self, length: usize) -> VecDeque<String> {
        let mut texts = self.plain_texts(length);
        if self.pasted && !self.is_atc_number() {
            texts.push_front(pasted(self.number, &texts[0]));
        }
        texts
    }

    /// The number of an ATC: 2200-A opens no other row under one that has not three digits.
    fn is_atc_number(&self) -> bool {
        self.key.starts_with("frm2200Av2020:") && self.key.ends_with("_Atc")
    }

    fn plain_texts(&self, length: usize) -> VecDeque<String> {
        let digits = digits(self.number, length);
        match self.field["t"].as_str() {
            Some("email") => [email(self.number, length)].into(),
            Some("phone") => [digits].into(),
            _ if self.is_atc_number() => [self::digits(self.number, 3)].into(),
            _ if self.key.ends_with("Day") => {
                [words(self.number, length), digits, "28".to_string()].into()
            }
            _ => [words(self.number, length), digits].into(),
        }
    }

    fn longest(&self) -> VecDeque<String> {
        let long = if self.key == ONE_LINE.0 {
            ONE_LINE.1
        } else {
            LONG
        };
        self.texts(self.field["m"].as_u64().map_or(long, |most| most as usize))
    }
}

pub(super) fn kind_of(field: &Value) -> &str {
    field["t"].as_str().unwrap_or("text")
}

/// The boxes of a page that take a text.
pub(super) fn text_boxes(shown: &BTreeMap<String, Value>) -> Vec<TextBox<'_>> {
    (shown.iter().enumerate())
        .filter(|(_, (_, field))| matches!(kind_of(field), "text" | "email" | "phone"))
        .map(|(number, (key, field))| TextBox {
            key,
            field,
            number,
            pasted: false,
        })
        .collect()
}

/// An amount for each box of a page that takes one.
fn amounts(shown: &BTreeMap<String, Value>) -> Map<String, Value> {
    (shown.iter())
        .filter(|(_, field)| matches!(kind_of(field), "money" | "num" | "int" | "pct"))
        .map(|(key, _)| (key.clone(), json!("10")))
        .collect()
}

/// `page` with a text and an amount in every box it opens for them, so that
/// each row is complete.
pub(super) fn with_every_row(
    page: &Page,
    shown: &BTreeMap<String, Value>,
    open: &BTreeSet<String>,
) -> Page {
    let boxes = text_boxes(shown);
    let boxes: Vec<&TextBox> = boxes.iter().collect();
    type_into(page, &boxes, &amounts(shown), open).0
}

/// The length a refusal names: "This box holds at most 40 characters."
fn most_letters(why: &str) -> Option<usize> {
    if why.starts_with("A TIN has 9 digits") {
        return Some(9);
    }
    let (_, most) = why.split_once("at most ")?;
    let most: String = most.chars().take_while(char::is_ascii_digit).collect();
    most.parse().ok()
}

/// The letters and digits of a text, A to Z and 0 to 9, in capitals; the peso
/// sign is the P it prints as, an N with a tilde `~` and an E with an accent `^`.
pub(super) fn squeezed(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{20b1}' => 'P',
            '\u{f1}' | '\u{d1}' => '~',
            '\u{e9}' | '\u{c9}' => '^',
            _ => c.to_ascii_uppercase(),
        })
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '~' | '^'))
        .collect()
}

/// A return as its page has it.
#[derive(Clone)]
pub(super) struct Page {
    pub(super) kind: AgentFormKind,
    draft: Value,
    pub(super) values: Value,
}

impl Page {
    pub(super) fn draft(&self) -> &Value {
        &self.draft
    }

    pub(super) fn of(kind: AgentFormKind, draft: &Value) -> Self {
        Self {
            kind,
            draft: draft.clone(),
            values: values_json(kind, draft).expect("the page's values"),
        }
    }

    /// The page after `edits`, with what it says of the ones it refuses.
    pub(super) fn with(
        &self,
        edits: &Map<String, Value>,
        open: &BTreeSet<String>,
    ) -> Result<(Self, Map<String, Value>), String> {
        let mut draft = self.draft.clone();
        let refused = apply_screen_edits(self.kind, &mut draft, edits, true, open)
            .map_err(|error| format!("{error:?}"))?;
        agent::compute(self.kind, &mut draft)?;
        let values = values_json(self.kind, &draft)?;
        let kind = self.kind;
        Ok((
            Self {
                kind,
                draft,
                values,
            },
            refused,
        ))
    }

    pub(super) fn shows(&self, key: &str) -> String {
        let whole = &combs::pool_texts(self.kind, &self.draft)[key];
        [whole, &self.values[key]]
            .into_iter()
            .filter_map(Value::as_str)
            .max_by_key(|text| text.len())
            .unwrap_or_default()
            .to_string()
    }

    /// The boxes the page keeps shut for now.
    pub(super) fn shut(&self) -> Map<String, Value> {
        conditions::off_boxes(self.kind, &self.draft, &self.values)
    }

    /// What the return files.
    pub(super) fn filed(&self) -> BTreeMap<String, String> {
        agent::field_map(self.kind, &self.draft).expect("a filed return")
    }

    /// The slug of the form's sheet and the values that print in it.
    fn print_input(&self) -> (&'static str, BTreeMap<String, String>) {
        let (fields, ..) =
            with_database(|db| print_map(db, self.kind, &self.draft)).expect("a print map");
        let slug = crate::bir_module::print_slug_for(self.kind.form_code()).expect("a sheet");
        (slug, fields)
    }

    /// The printed return.
    pub(super) fn printed(&self) -> bir_sheet::FilledSheet {
        let (slug, fields) = self.print_input();
        let sheet = bir_sheet::embedded_sheet(slug).expect("a sheet");
        bir_sheet::fill_sheet(&sheet, &fields).expect("a filled sheet")
    }

    /// The pages Print and Save as PDF give, or why they give none.
    fn pdf(&self) -> Result<usize, String> {
        let (slug, fields) = self.print_input();
        let input = bir_sheet::PrintState::new(slug, 1, fields, None, false)
            .map_err(|error| error.to_string())?;
        let pdf = crate::native_print::native_pdf_for(&input, self.kind.form_code())?;
        Ok(pdf.page_count)
    }

    /// The texts of the printed return, a box each, in the order they are printed.
    pub(super) fn paper(&self) -> Vec<String> {
        let printed = self.printed();
        let code = self.kind.form_code();
        for text in runs(&printed) {
            assert!(!text.contains(NOT_DRAWN), "{code} draws {text:?}");
        }
        texts(&printed)
    }
}

/// Every text a printed return draws in its boxes.
fn runs(printed: &bir_sheet::FilledSheet) -> impl Iterator<Item = &str> {
    (printed.papers.iter())
        .flat_map(|paper| {
            (paper.pages.iter().flat_map(|page| &page.cells))
                .chain(paper.strips.iter().flat_map(|strip| &strip.cells))
        })
        .flat_map(|cell| &cell.runs)
        .map(|run| run.text.text.as_str())
}

/// The texts of a printed return, a box each, in the order they are printed.
pub(super) fn texts(printed: &bir_sheet::FilledSheet) -> Vec<String> {
    let mut texts = Vec::new();
    for paper in &printed.papers {
        let boxes = (paper.pages.iter().flat_map(|page| &page.cells))
            .chain(paper.strips.iter().flat_map(|strip| &strip.cells));
        for cell in boxes {
            // Letters in boxes of their own are one text; a text over some of the boxes is another.
            let (letters, over): (Vec<_>, Vec<_>) =
                cell.runs.iter().partition(|run| run.slot_index.is_some());
            let letters: String = letters.iter().map(|run| run.text.text.as_str()).collect();
            let over = over.iter().map(|run| run.text.text.clone());
            texts.extend(
                [letters]
                    .into_iter()
                    .chain(over)
                    .map(|text| squeezed(&text)),
            );
        }
    }
    texts.retain(|text| !text.is_empty());
    texts
}

/// Types the longest text each of `boxes` takes, beside `amounts`, again until
/// the page takes no more of them: a row opens once the row over it is
/// complete. Gives the page, what it shows of each text it took, and what it
/// says of the others.
pub(super) fn type_into<'a>(
    page: &Page,
    boxes: &[&TextBox<'a>],
    amounts: &Map<String, Value>,
    open: &BTreeSet<String>,
) -> (Page, BTreeMap<&'a str, String>, BTreeMap<&'a str, String>) {
    let mut page = page.clone();
    let mut trials: BTreeMap<&str, VecDeque<String>> =
        boxes.iter().map(|one| (one.key, one.longest())).collect();
    let mut taken: BTreeSet<&'a str> = BTreeSet::new();
    let mut refused: BTreeMap<&'a str, String> = BTreeMap::new();
    let mut idle = 0;
    // A pasted text is one more text to try.
    let tries = 2 + usize::from(boxes.iter().any(|one| one.pasted));
    while idle < tries {
        let typed: Vec<_> = (boxes.iter())
            .filter(|one| !taken.contains(one.key))
            .map(|one| (one.key.to_string(), json!(trials[one.key][0])))
            .collect();
        if typed.is_empty() {
            break;
        }
        let mut edits = amounts.clone();
        edits.extend(typed);
        idle += 1;
        let (after, whys) = match page.with(&edits, open) {
            Ok(after) => after,
            Err(why) => {
                refused.extend(boxes.iter().map(|one| (one.key, why.clone())));
                break;
            }
        };
        for one in boxes {
            let Some(typed) = edits.get(one.key).and_then(Value::as_str) else {
                continue;
            };
            let shown = squeezed(&after.shows(one.key));
            let start: String = shown.chars().take(3).collect();
            let why = match whys.get(one.key) {
                Some(why) => why.as_str().unwrap_or_default().to_string(),
                None if !start.is_empty() && squeezed(typed).starts_with(&start) => {
                    taken.insert(one.key);
                    refused.remove(one.key);
                    idle = 0;
                    continue;
                }
                None => format!("the page shows {shown:?}"),
            };
            let tries = trials.get_mut(one.key).expect("its texts");
            tries.rotate_left(1);
            if let Some(most) = most_letters(&why).filter(|most| *most < typed.chars().count()) {
                *tries = one.texts(most);
                idle = 0;
            }
            refused.insert(one.key, why);
        }
        page = after;
    }
    let mut shown = BTreeMap::new();
    for key in taken {
        let text = page.shows(key);
        if squeezed(&text).is_empty() {
            refused.insert(key, String::from("the page clears it"));
        } else {
            shown.insert(key, text);
        }
    }
    (page, shown, refused)
}

/// How a text stands on the paper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum OnPaper {
    Whole,
    /// These letters of it, a dot for each of the others.
    Cut(String),
    Nowhere,
}

/// Whether `rest` stands in boxes not `used` yet, a piece to a box. The box that
/// holds the most of it comes first; where the rest is in no other box, as after
/// the shortened copy in a page's header, the next one is tried.
fn in_pieces(rest: &str, texts: &[String], used: &mut BTreeSet<usize>) -> bool {
    if rest.is_empty() {
        return true;
    }
    let mut holding: Vec<(usize, usize)> = (texts.iter().enumerate())
        .filter(|(at, _)| !used.contains(at))
        .filter_map(|(at, text)| {
            let most = rest.len().min(text.len());
            (1..=most)
                .rev()
                .find(|n| text.ends_with(&rest[..*n]) || (*n == rest.len() && text.contains(rest)))
                .map(|n| (n, at))
        })
        .filter(|(held, _)| *held >= rest.len().min(3))
        .collect();
    holding.sort_by_key(|(held, at)| (std::cmp::Reverse(*held), *at));
    // Copies of one text, such as the headers of the pages, are one try.
    holding.dedup_by(|a, b| texts[a.1] == texts[b.1]);
    holding.into_iter().any(|(held, at)| {
        used.insert(at);
        let whole = in_pieces(&rest[held..], texts, used);
        used.remove(&at);
        whole
    })
}

/// The name in full on two lines, with a shortened copy of it in a header.
#[test]
fn a_shortened_copy_hides_no_whole_text() {
    let paper = |texts: &[&str]| texts.iter().map(ToString::to_string).collect::<Vec<_>>();
    let name = "JUANA DELA CRUZ TRADING";
    let whole = paper(&["JUANADELACRUZTR", "JUANADELACR", "UZTRADING"]);
    assert_eq!(on_paper(name, &whole), OnPaper::Whole);
    let cut = paper(&["JUANADELACRUZTR", "JUANADELACR"]);
    assert_eq!(
        on_paper(name, &cut),
        OnPaper::Cut("JUANADELACRUZTR.....".to_string())
    );
}

/// Looks for `text` in one box or, a piece to a box, over several.
pub(super) fn on_paper(text: &str, texts: &[String]) -> OnPaper {
    let wanted = squeezed(text);
    if texts.iter().any(|text| text.contains(&wanted)) {
        return OnPaper::Whole;
    }
    if in_pieces(&wanted, texts, &mut BTreeSet::new()) {
        return OnPaper::Whole;
    }
    // Six letters in a row are no chance: no other text holds them.
    let piece = wanted.len().min(6);
    let mut held = vec![false; wanted.len()];
    for from in 0..=wanted.len() - piece {
        let part = &wanted[from..from + piece];
        if texts.iter().any(|text| text.contains(part)) {
            held[from..from + piece].fill(true);
        }
    }
    if held.iter().all(|held| !held) {
        return OnPaper::Nowhere;
    }
    let letters = wanted.chars().zip(held);
    OnPaper::Cut(
        letters
            .map(|(c, held)| if held { c } else { '.' })
            .collect(),
    )
}

/// What became of the text for a box.
#[derive(Clone, Debug)]
enum Told {
    Printed(OnPaper, String),
    /// The page's words for a text it does not take.
    Refused(String),
}

impl Told {
    fn is_whole(&self) -> bool {
        matches!(self, Self::Printed(OnPaper::Whole, _))
    }

    /// Whether another answer of the page may open the box.
    fn may_open(&self) -> bool {
        matches!(self, Self::Refused(why) if !TAKES_NO_TEXT.iter().any(|no| why.contains(no)))
    }
}

/// Every text box of a form and what became of its text: the first cut, else the best of all returns it was typed into.
fn typed_texts<'a>(
    kind: AgentFormKind,
    boxes: &[TextBox<'a>],
    shown: &BTreeMap<String, Value>,
    reasons: &BTreeMap<String, String>,
) -> BTreeMap<&'a str, Told> {
    let code = kind.form_code();
    let open: BTreeSet<String> = shown.keys().cloned().collect();
    let mut told: BTreeMap<&'a str, Told> = BTreeMap::new();
    let tell = |told: &mut BTreeMap<&'a str, Told>,
                page: &Page,
                typed: &[&TextBox<'a>],
                amounts: &Map<String, Value>| {
        let (after, taken, refused) = type_into(page, typed, amounts, &open);
        let any = !taken.is_empty();
        let paper = if any { after.paper() } else { Vec::new() };
        for (key, text) in taken {
            let new = on_paper(&text, &paper);
            let old = told.get(key);
            let keeps = old.is_some_and(|old| {
                old.is_whole() && new == OnPaper::Nowhere
                    || matches!(old, Told::Printed(OnPaper::Cut(_), _))
            });
            if !keeps {
                told.insert(key, Told::Printed(new, text));
            }
        }
        for (key, why) in refused {
            if !matches!(told.get(key), Some(Told::Printed(..))) {
                told.insert(key, Told::Refused(why));
            }
        }
        any
    };
    let waiting = |told: &BTreeMap<&'a str, Told>| -> Vec<&TextBox<'a>> {
        (boxes.iter())
            .filter(|one| told.get(one.key).is_some_and(Told::may_open))
            .collect()
    };
    let none = Map::new();
    let mut drafts = print_key_sources::sample_drafts(code);
    if code != "2307" {
        drafts.push(self::open(code, page_period_of(code))["draft"].clone());
    }
    for draft in &drafts {
        let page = Page::of(kind, draft);
        let left: Vec<&TextBox> = (boxes.iter())
            .filter(|one| told.get(one.key).is_none_or(|told| !told.is_whole()))
            .collect();
        if tell(&mut told, &page, &left, &none) {
            // What does not stand there beside all the others may stand there alone.
            for one in left {
                if matches!(told.get(one.key), Some(Told::Printed(OnPaper::Nowhere, _)))
                    && !reasons.contains_key(one.key)
                {
                    tell(&mut told, &page, &[one], &none);
                }
            }
        }
    }
    // The answers of the page from its top to its foot: each may open boxes, and answers under it.
    let mut fields: Vec<(&String, &Value)> = shown.iter().collect();
    fields.sort_by_key(|(_, field)| field["place"].as_u64());
    let mut page = Page::of(kind, drafts.last().expect("a return"));
    let mut shut = page.shut();
    let answers = (fields.iter())
        .filter(|(_, field)| matches!(kind_of(field), "chk" | "radio" | "sel"))
        .flat_map(|(key, field)| {
            let offered = print_key_sources::trials(field, "").into_iter().take(8);
            offered.map(move |answer| Map::from_iter([((*key).clone(), json!(answer))]))
        });
    for answer in answers {
        let still = waiting(&told);
        if still.is_empty() {
            return told;
        }
        let Ok((answered, refused)) = page.with(&answer, &open) else {
            continue;
        };
        if !refused.is_empty() {
            continue;
        }
        let now = answered.shut();
        let typed: Vec<&TextBox> = (still.into_iter())
            .filter(|one| !now.contains_key(one.key))
            .collect();
        if !typed.is_empty() {
            tell(&mut told, &answered, &typed, &none);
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
            let (after, refused) = page.with(&edit, &open).expect("the page");
            assert!(refused.is_empty(), "{code}: {refused:?}");
            page = after;
        }
        pages.push(page);
    }
    // Last every text on one return, beside an amount in every box for one, so that each row is complete.
    let amounts = amounts(shown);
    for page in pages {
        for amounts in [&none, &amounts] {
            let still = waiting(&told);
            tell(&mut told, &page, &still, amounts);
        }
        tell(
            &mut told,
            &page,
            &boxes.iter().collect::<Vec<_>>(),
            &amounts,
        );
    }
    told
}

/// Why a form's paper has no box for a key, from its sheet.
pub(super) fn reasons(code: &str) -> BTreeMap<String, String> {
    let slug = crate::bir_module::print_slug_for(code).expect("a sheet");
    let sheet = bir_sheet::embedded_sheet(slug).expect("a sheet");
    let named = sheet.writer_cells.not_joined.iter();
    named
        .filter(|row| !row.reason.starts_with("prints from"))
        .flat_map(|row| {
            let reason = row.reason.clone();
            (row.writer_keys.iter()).map(move |key| (key.clone(), reason.clone()))
        })
        .collect()
}

/// Types the longest text into every text box of all 44 forms, from a paste
/// when `pasted`: each is whole on the paper. Gives the boxes that took the text.
fn each_text_is_whole(pasted: bool) -> BTreeMap<&'static str, BTreeMap<String, String>> {
    let mut took: BTreeMap<&str, BTreeMap<String, String>> = BTreeMap::new();
    let mut faults = Vec::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut left_out: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut forms = 0;
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let start = std::time::Instant::now();
        let shown = print_key_sources::shown_fields(schema_entry(code).expect("schema"));
        let mut boxes = text_boxes(&shown);
        for one in &mut boxes {
            one.pasted = pasted;
        }
        let reasons = reasons(code);
        let mut whole = 0;
        let mut without: BTreeMap<&str, usize> = BTreeMap::new();
        for (key, told) in typed_texts(kind, &boxes, &shown, &reasons) {
            let named = LEFT_OUT
                .iter()
                .find(|(form, start, _)| *form == code && key.starts_with(start));
            if let Told::Printed(_, text) = &told {
                (took.entry(code).or_default()).insert(key.to_string(), text.clone());
            }
            let class = match &told {
                Told::Printed(OnPaper::Whole, _) => "whole",
                Told::Printed(OnPaper::Cut(letters), text) => {
                    faults.push(format!("{code} {key}: {text:?} is cut to {letters}"));
                    "cut"
                }
                Told::Printed(OnPaper::Nowhere, _) if reasons.contains_key(key) => "not on paper",
                Told::Refused(why) if !told.may_open() => {
                    let why = TAKES_NO_TEXT.iter().find(|no| why.contains(**no));
                    *without.entry(*why.expect("a reason")).or_default() += 1;
                    "takes no text"
                }
                _ if named.is_some() => {
                    left_out.extend(named.map(|(form, start, _)| (*form, *start)));
                    "left out"
                }
                Told::Printed(OnPaper::Nowhere, text) => {
                    faults.push(format!("{code} {key}: {text:?} prints nowhere"));
                    "nowhere"
                }
                Told::Refused(why) => {
                    faults.push(format!("{code} {key}: no text goes in: {why}"));
                    "refused"
                }
            };
            whole += usize::from(class == "whole");
            *counts.entry(class).or_default() += 1;
        }
        forms += usize::from(whole > 0);
        eprintln!(
            "{code}: {whole} of {} whole, {:.1} s, no text goes into {without:?}",
            boxes.len(),
            start.elapsed().as_secs_f32()
        );
    }
    eprintln!("{counts:?}");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert_eq!(forms, 44);
    let named: BTreeSet<_> = LEFT_OUT
        .iter()
        .map(|(form, start, _)| (*form, *start))
        .collect();
    assert_eq!(left_out, named, "a box that is left out for nothing");
    took
}

#[test]
fn every_typed_text_is_whole_on_the_paper() {
    if crate::test_isolation::isolate() {
        return;
    }
    setup();
    each_text_is_whole(false);
}

/// The boxes for a number or a date, by a part of their key: the page takes
/// digits alone in them.
const TAKES_DIGITS: [&str; 5] = ["TIN", "BranchCode", "Amt", "_Atc", "frm2307:txtPeriod"];

/// Whatever a paste brings into a text box of a form, the letters beside it
/// are on the paper, the pages make a PDF, and the return files it as typed.
#[test]
fn every_text_box_prints_what_a_paste_brings() {
    if crate::test_isolation::isolate() {
        return;
    }
    setup();
    let odd = PASTED[0];
    let took = each_text_is_whole(true);
    let mut faults = Vec::new();
    let mut digits_only = 0;
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let shown = print_key_sources::shown_fields(schema_entry(code).expect("schema"));
        let open: BTreeSet<String> = shown.keys().cloned().collect();
        let mut boxes = text_boxes(&shown);
        for one in &mut boxes {
            one.pasted = true;
        }
        let boxes: Vec<&TextBox> = boxes.iter().collect();
        let check = |after: &Page, taken: &BTreeMap<&str, String>| {
            let mut faults = Vec::new();
            // Where the letters beside it are in capitals, an accented one is too.
            let mixed = |text: &&str| {
                text.contains(['\u{f1}', '\u{e9}'])
                    && text.contains(|c: char| c.is_ascii_uppercase())
                    && !text.contains(|c: char| c.is_ascii_lowercase())
            };
            for text in runs(&after.printed()).filter(mixed) {
                faults.push(format!("{code}: small letters in {text:?}"));
            }
            // The first letters as typed, or as BIR's page writes them with escape().
            let filed = after.filed();
            for (key, text) in taken.iter().filter(|(key, _)| filed.contains_key(**key)) {
                // BIR's page cannot cut such an address into its two lines, so
                // Check refuses it before the return is filed.
                if ["frm0619E:txtAddress", "frm0619F:txtAddress"].contains(key) {
                    continue;
                }
                let start: String = text.chars().take(3).collect();
                let start = start.to_lowercase();
                let escaped = start.replace(odd, &format!("%u{:04x}", u32::from(odd)));
                let files = |value: &String| {
                    let value = value.to_lowercase();
                    value.contains(&start) || value.contains(&escaped)
                };
                if !filed.values().any(files) {
                    faults.push(format!("{code} {key}: {text:?} is not filed as typed"));
                }
            }
            match after.pdf() {
                Ok(pages) if pages == bir_sheet::layout(&after.printed()).expect("pages").len() => {
                }
                Ok(pages) => faults.push(format!("{code}: {pages} pages in the PDF")),
                Err(why) => faults.push(format!("{code}: no PDF: {why}")),
            }
            faults
        };
        let mut page = None;
        for draft in print_key_sources::sample_drafts(code) {
            let before = Page::of(kind, &draft);
            let (after, mut taken, _) = type_into(&before, &boxes, &amounts(&shown), &open);
            taken.retain(|_, text| text.contains(odd));
            assert!(!taken.is_empty(), "{code}: no box takes a pasted text");
            faults.extend(check(&after, &taken));
            page = Some(with_every_row(&before, &shown, &open));
        }
        // A box of a row that opens late has had its other text: now this one.
        let page = page.expect("a sample return");
        for one in &boxes {
            if took[code]
                .get(one.key)
                .is_none_or(|text| text.contains(odd))
            {
                continue;
            }
            if TAKES_DIGITS.iter().any(|part| one.key.contains(part)) {
                digits_only += 1;
                continue;
            }
            let edit = Map::from_iter([(one.key.to_string(), json!(one.longest()[0]))]);
            let (after, refused) = page.with(&edit, &open).expect("the page");
            let text = after.shows(one.key);
            if !refused.is_empty() || !text.contains(odd) {
                faults.push(format!(
                    "{code} {}: takes no pasted text: {refused:?}",
                    one.key
                ));
                continue;
            }
            let whole = on_paper(&text, &after.paper());
            if whole != OnPaper::Whole {
                faults.push(format!("{code} {}: {text:?} is {whole:?}", one.key));
            }
            faults.extend(check(&after, &BTreeMap::from([(one.key, text)])));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert_eq!(digits_only, 126, "the boxes that take digits alone");
}

/// The boxes of a form's page that are two lines of one item on its paper, the
/// first line and the second.
fn lines_of_one_item(code: &str, shown: &BTreeMap<String, Value>) -> Vec<[String; 2]> {
    let slug = crate::bir_module::print_slug_for(code).expect("a sheet");
    let sheet = bir_sheet::embedded_sheet(slug).expect("a sheet");
    let named: BTreeMap<String, String> = (sheet.writer_cells.joins.iter())
        .filter(|join| shown.contains_key(&join.writer_key))
        .filter_map(|join| {
            Some((
                join.printed.as_ref()?.to_lowercase(),
                join.writer_key.clone(),
            ))
        })
        .collect();
    let mut items = Vec::new();
    for (name, second) in &named {
        for (one, two) in [
            (" (line 1)", " (line 2)"),
            (" (first line)", " (second line)"),
            (", line 1", ", line 2"),
            (", first line", ", second line"),
        ] {
            let Some(item) = name.strip_suffix(two) else {
                continue;
            };
            let first = named.get(item).or(named.get(&format!("{item}{one}")));
            items.extend(first.map(|first| [first.clone(), second.clone()]));
        }
    }
    items
}

/// Where a filer types an item in two boxes, a line each, the words of both
/// stand on the paper one after the other, with a space between the lines.
#[test]
fn two_lines_typed_one_by_one_have_a_space_between_them_on_the_paper() {
    const FIRST: &str = "DEPARTMENT OF EDUCATION SCHOOLS DIVISION OFFICE";
    const SECOND: &str = "CITY OF SAN JOSE DEL MONTE";
    if crate::test_isolation::isolate() {
        return;
    }
    setup();
    let name: Vec<&str> = (FIRST.split(' ')).chain(SECOND.split(' ')).collect();
    let mut typed = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let shown = print_key_sources::shown_fields(schema_entry(code).expect("schema"));
        let items = lines_of_one_item(code, &shown);
        if items.is_empty() {
            continue;
        }
        let edits = (items.iter())
            .flat_map(|[first, second]| [(first, FIRST), (second, SECOND)])
            .map(|(key, text)| (key.clone(), json!(text)))
            .collect();
        let draft = self::open(code, page_period_of(code))["draft"].clone();
        let (page, refused) = Page::of(kind, &draft)
            .with(&edits, &shown.keys().cloned().collect())
            .expect("the page");
        assert!(refused.is_empty(), "{code}: {refused:?}");
        let printed = page.printed();
        let cells = (printed.papers.iter())
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells);
        // A line longer than its boxes prints as one text, not a letter to a box.
        let words: Vec<&str> = cells
            .flat_map(|cell| &cell.runs)
            .filter(|run| run.slot_index.is_none())
            .flat_map(|run| run.text.text.split_whitespace())
            .collect();
        let times = words.windows(name.len()).filter(|words| *words == name);
        assert_eq!(times.count(), items.len(), "{code}: {words:?}");
        typed.extend(
            items
                .into_iter()
                .map(|[first, _]| format!("{code} {first}")),
        );
    }
    let employer = |row| format!("1700 frm1700:txtPg2I{row}PartVIEmployerName1");
    assert_eq!(typed, [1, 2, 3, 4].map(employer));
}

/// The name, the address and the other lines of a tax profile, longer than any
/// box: whole on every form whose paper asks for them.
#[test]
fn every_text_of_the_tax_profile_is_whole_on_the_paper() {
    if crate::test_isolation::isolate() {
        return;
    }
    let texts = [
        ("full_name", words(1001, 150)),
        ("registered_address", words(1002, 200)),
        ("line_of_business", words(1003, 100)),
        ("phone", digits(1004, 20)),
        ("email", email(1005, 60)),
    ];
    let mut faults = Vec::new();
    for taxpayer_type in ["Corporation", "Individual"] {
        use_ephemeral_database();
        clear_trigger_records();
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
            // The certificate has its own withholding agent and payee.
            if code == "2307" {
                continue;
            }
            let draft = open(code, page_period_of(code))["draft"].clone();
            let paper = Page::of(kind, &draft).paper();
            for (fact, text) in &texts {
                let absent = NOT_ON_PAPER
                    .iter()
                    .any(|(of, forms)| of == fact && forms.contains(&code))
                    || *fact == "line_of_business" && !WITH_LINE_OF_BUSINESS.contains(&code);
                let whole = on_paper(text, &paper);
                if (whole == OnPaper::Whole) == absent {
                    faults.push(format!("{taxpayer_type} {code} {fact}: {whole:?}"));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
