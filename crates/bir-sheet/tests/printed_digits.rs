//! What a person reads in a letter box where BIR prints digits of its own:
//! the value, and nothing else. The year's `20` stands before the two boxes
//! the sheet opens, a TIN's five branch zeros and 1702-Q's rates after them.

mod support;

use std::collections::BTreeMap;

use bir_core::forms::form_1702q::Form1702qDraft;
use bir_sheet::{CellData, FilledSheet, Op, PageOps, TextAlign, TextOp, arimo_width_pt};
use support::{fill_sheet, printed_cell};

const RATE_A: &str = "derived:sched1_rate_a";
const TAX_A: &str = "derived:Sched1:txtTax11A";
const MCIT_RATE: &str = "derived:sched3_rate";

/// A printed digit or point: the middle of its base on the paper, its size.
#[derive(Debug)]
struct Figure {
    ch: char,
    x: f64,
    y: f64,
    size: f64,
}

/// Every digit and point of `text`.
fn figures(text: &TextOp) -> Vec<Figure> {
    let width = |part: &str| {
        arimo_width_pt(part, text.size)
            + part.chars().count() as f64 * text.spacing.letter
            + part.matches(' ').count() as f64 * text.spacing.word
    };
    let start = match text.align {
        TextAlign::Center => text.x - width(&text.text) / 2.0,
        TextAlign::Right => text.x - width(&text.text),
        _ => text.x,
    };
    let [a, b, c, d, e, f] = text.matrix;
    text.text
        .char_indices()
        .filter(|(_, ch)| ch.is_ascii_digit() || *ch == '.')
        .map(|(at, ch)| {
            let x =
                start + width(&text.text[..at]) + arimo_width_pt(&ch.to_string(), text.size) / 2.0;
            let y = text.anchor_y;
            Figure {
                ch,
                x: a * x + c * y + e,
                y: b * x + d * y + f,
                size: text.size,
            }
        })
        .collect()
}

/// The digits and points a person reads in the boxes of `cell`, left to right.
/// A caption with a letter in it (1604-F's "7A ZIP Code") is no digit of a box.
fn read(page: &PageOps, to_paper: [f64; 6], cell: &CellData) -> Vec<Figure> {
    let [a, _, _, d, e, f] = to_paper;
    let inside = |x: f64, y: f64| {
        cell.comb_slots.iter().any(|slot| {
            (a * slot.x + e..=a * (slot.x + slot.w) + e).contains(&x)
                && (d * slot.y + f..=d * (slot.y + slot.h) + f).contains(&y)
        })
    };
    let mut read: Vec<Figure> = page
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text(text) if !text.text.contains(char::is_alphabetic) => Some(figures(text)),
            _ => None,
        })
        .flatten()
        .filter(|figure| inside(figure.x, figure.y))
        .collect();
    read.sort_by(|one, other| one.x.total_cmp(&other.x));
    read
}

/// What is read in each comb the app fills, by its cell's id and key.
fn combs(filled: &FilledSheet) -> BTreeMap<(String, String), String> {
    let text = |read: Vec<Figure>| read.into_iter().map(|figure| figure.ch).collect();
    combs_read(filled)
        .into_iter()
        .map(|(place, read)| (place, text(read)))
        .collect()
}

fn combs_read(filled: &FilledSheet) -> BTreeMap<(String, String), Vec<Figure>> {
    let drawn = bir_sheet::layout(filled).expect("layout");
    let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
    pages
        .zip(&drawn)
        .flat_map(|(page, drawn)| {
            page.cells
                .iter()
                .map(|filled| &filled.cell)
                .filter(|cell| !cell.writer_key.is_empty() && !cell.comb_slots.is_empty())
                .map(|cell| {
                    let place = (cell.id.clone(), cell.writer_key.clone());
                    (place, read(drawn, page.transform, cell))
                })
        })
        .collect()
}

/// The values of a comb where BIR prints digits: a year's last two digits, a
/// TIN with its branch, rates, whole and with decimals, and column A's tax.
fn values(key: &str) -> &'static [&'static str] {
    match key {
        RATE_A | MCIT_RATE => &[" 0", " 1", " 2", " 5", "10", "25", "1.5", "12.5", "1.08"],
        TAX_A => &["           0", "       57000", "123456789012", "875000.49"],
        _ if key.starts_with("derived:tin_digits") => &["12345678800000", "12345678800123"],
        _ if key.ends_with("Year") => &["25"],
        _ => &[],
    }
}

#[test]
fn a_value_is_all_that_is_read_where_bir_prints_digits_too() {
    let mut places = Vec::new();
    let mut points = Vec::new();
    let mut wrong = Vec::new();
    for slug in bir_sheet::embedded_slugs() {
        let blank = combs(&fill_sheet(slug, &BTreeMap::new()).expect("blank"));
        for ((id, key), printed) in blank {
            if printed.is_empty() {
                continue;
            }
            // An amount's own decimal point, in a box between its boxes.
            if printed == "." {
                points.push((slug, id));
                continue;
            }
            assert!(
                !values(&key).is_empty(),
                "{slug} {id}: BIR prints {printed} in the boxes of {key}, which no value here fills"
            );
            for value in values(&key) {
                let fields = BTreeMap::from([(key.clone(), (*value).to_string())]);
                let read = combs(&fill_sheet(slug, &fields).expect("filled"))
                    .remove(&(id.clone(), key.clone()))
                    .expect("the same comb");
                let printed_before = if key.ends_with("Year") { "20" } else { "" };
                if read != format!("{printed_before}{}", value.trim()) {
                    wrong.push(format!("{slug} {id} {key}: {read} for {value}"));
                }
            }
            places.push((slug, printed));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(points, [("1801-2018", "p1c57".to_string())]);
    let count = |digits: &str| {
        places
            .iter()
            .filter(|(_, printed)| printed == digits)
            .count()
    };
    assert_eq!((count("20"), count("00000")), (4, 17), "{places:?}");
    let of_1702q: Vec<&str> = places
        .iter()
        .filter(|(slug, printed)| *slug == "1702q-2018" && printed != "00000")
        .map(|(_, printed)| printed.as_str())
        .collect();
    assert_eq!(of_1702q, ["0", "000", "2"]);
    assert_eq!(places.len(), 4 + 17 + 3, "{places:?}");
}

/// 1702-Q: a typed rate reaches its boxes with every decimal typed.
#[test]
fn a_typed_1702q_rate_is_read_as_typed() {
    let profile = bir_sheet_test_fixtures::dummy_profile("1702Q", "Corporation");
    let mut draft = Form1702qDraft::new_from_profile(&profile, 2022, 2);
    draft.atc = "IC010_25%".to_string();
    draft.atc_mcit = true;
    draft.year_end_month = 8;
    draft.tax_period_basis = bir_core::forms::form_2551q::TaxPeriodBasis::Fiscal;
    for (mcit, regular, special, reads) in [
        ("0.00", "0.00", 0.0, ["0", "0", "0", "0"]),
        ("1.00", "25.00", 5.0, ["1", "25", "5", "0"]),
        ("1.5", "27.5", 2.5, ["1.5", "27.5", "2", "5"]),
        ("5.00", "10.00", 10.0, ["5", "10", "10", "0"]),
        ("12.5", "1.00", 12.5, ["12.5", "1", "12", "5"]),
        ("1.08", "29.17", 2.25, ["1.08", "29.17", "2", "25"]),
    ] {
        draft.mcit_rate_text = mcit.to_string();
        draft.regular_rate_text = regular.to_string();
        draft.special.rate = special;
        draft.recompute();
        let filled = fill_sheet("1702q-2018", &draft.to_print_field_map()).expect("filled");
        let read = combs(&filled);
        let of = |key: &str| {
            let of_key = |((_, own), _): &(&(String, String), &String)| own == key;
            read.iter()
                .find(of_key)
                .expect("the rate's comb")
                .1
                .as_str()
        };
        assert_eq!(
            [
                of(MCIT_RATE),
                of("derived:sched2_rate"),
                of("derived:sched1_rate_b_whole"),
                // The one box after the printed point.
                printed_cell(&filled, "p2c44").0.as_str(),
            ],
            reads
        );
        assert_eq!((of(RATE_A), of(TAX_A)), ("0", "0"));
    }
}

/// Every rate of Schedule 2 and Schedule 3 prints alike, whole or with
/// decimals: its digits in one size on one line, the last one in the last box.
#[test]
fn the_1702q_rates_stand_alike_whole_and_with_decimals() {
    for key in ["derived:sched2_rate", MCIT_RATE] {
        let read = |rate: &str| {
            let fields = BTreeMap::from([(key.to_string(), rate.to_string())]);
            let filled = fill_sheet("1702q-2018", &fields).expect("filled");
            let mut combs = combs_read(&filled).into_iter();
            combs.find(|((_, own), _)| own == key).expect("its comb").1
        };
        let whole = read(" 2");
        let [two] = whole.as_slice() else {
            panic!("{key}: {whole:?}");
        };
        for rate in [" 0", " 1", " 5", "10", "25", "1.5", "12.5", "27.5", "1.08"] {
            let digits = read(rate);
            let text: String = digits.iter().map(|digit| digit.ch).collect();
            assert_eq!(text, rate.trim(), "{key}");
            let last = digits.last().expect("digits");
            assert!(
                (last.x - two.x).abs() < 0.05 && (last.y - two.y).abs() < 0.05,
                "{key} {rate}: {last:?} beside {two:?}"
            );
            assert!(
                digits
                    .iter()
                    .all(|digit| (digit.size - two.size).abs() < 0.01),
                "{key} {rate}: {digits:?} beside {two:?}"
            );
        }
    }
}
