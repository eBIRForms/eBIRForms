//! Every value of every form is on the paper whole. The painters clip a value
//! to its box: its ink, measured on the letters' own outlines as the painters
//! set them, stays inside that box on all four sides.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::row_line_clearance_tests::frames;
use super::{
    Op, TextAnchor, TextOp, caption_fallback_font, caption_font, line_under_box, placed_values,
    row_lines, text_op,
};
use crate::model::{FilledSheet, SheetData, TextAlign};
use crate::pdf::{Face, Fonts, GlyphFace, TextMeasure, lay_out, layout_text_lines, spaced_width};

/// What rounding may take off a letter, in points on the paper.
const HAIRLINE_PT: f64 = 0.02;

/// The sides of a box as the measurements below name them.
const SIDES: [&str; 4] = ["left", "top", "right", "foot"];

/// The left, top, right and foot of the ink of `text` where the painters set
/// it, in the space of its box. `None` where a line of it is left out.
pub(super) fn ink_of(text: &TextOp, fonts: &mut Fonts) -> Option<[f64; 4]> {
    assert_eq!(text.weight, 400, "the outlines below are the regular ones");
    let face = Face {
        family: text.face.clone(),
        weight: text.weight,
        italic: text.italic,
    };
    let other = Fonts::fallback_face(&face);
    fonts.load(&face).expect("the face");
    fonts.load(&other).expect("its fallback");
    let (own_font, other_font) = (&fonts.faces[&face], &fonts.faces[&other]);
    let measure = TextMeasure::new(own_font, other_font, text.size as f32).expect("a measure");
    let own = caption_font(&text.face, text.weight, text.italic);
    let other = caption_fallback_font(text.weight, text.italic);
    let (own, other) = (own.measures(text.size), other.measures(text.size));
    let (letter, word) = (text.spacing.letter as f32, text.spacing.word as f32);
    let lines = layout_text_lines(text, &measure);
    if lines.len() < text.text.split('\n').count() {
        return None;
    }
    let none = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut ink = none;
    for (line, anchor_y) in lines {
        let width = f64::from(spaced_width(&line, &measure, letter, word));
        let mut pen = match text.align {
            TextAlign::Center => text.x - width / 2.0,
            TextAlign::Right => text.x - width,
            TextAlign::Left | TextAlign::Justify => text.x,
        };
        let baseline = match text.anchor {
            TextAnchor::Baseline => anchor_y,
            TextAnchor::Middle => anchor_y + f64::from(measure.ascent + measure.descent) / 2.0,
        };
        for glyph in lay_out(&line, &measure, letter, word).expect("every letter has a glyph") {
            let font = match glyph.face {
                GlyphFace::Primary => &own,
                GlyphFace::Fallback => &other,
            };
            let bounds = font.glyphs.bounds(skrifa::GlyphId::new(glyph.id));
            if let Some(bounds) = bounds.filter(|bounds| bounds.x_max > bounds.x_min) {
                let at = |edge: f32| f64::from(edge) * font.unit;
                ink[0] = ink[0].min(pen + at(bounds.x_min));
                ink[1] = ink[1].min(baseline - at(bounds.y_max));
                ink[2] = ink[2].max(pen + at(bounds.x_max));
                ink[3] = ink[3].max(baseline - at(bounds.y_min));
            }
            pen += f64::from(glyph.x_advance) * text.size;
        }
    }
    Some(ink)
}

/// How far the ink of a clipped `text` reaches out of its box on each side, in
/// points on the paper. `None` where a whole line of it is left out.
fn reach_out(text: &TextOp, fonts: &mut Fonts) -> Option<[f64; 4]> {
    let [left, top, right, foot] = ink_of(text, fonts)?;
    let across = text.matrix[0].hypot(text.matrix[1]);
    let down = text.matrix[2].hypot(text.matrix[3]);
    Some([
        (text.box_x - left) * across,
        (text.box_y - top) * down,
        (right - text.box_x - text.w) * across,
        (foot - text.box_y - text.h) * down,
    ])
}

/// A value the paper does not hold whole: its cell, what is cut and how much.
struct Cut {
    cell: String,
    side: &'static str,
    by: f64,
    text: String,
}

/// The values of `filled` that lose ink, and how many it has.
fn cuts(filled: &FilledSheet, fonts: &mut Fonts) -> (Vec<Cut>, usize) {
    let (mut cuts, mut count) = (Vec::new(), 0);
    for (_, cells, rules, matrix, top) in frames(filled) {
        for (cell, values) in cells.iter().zip(placed_values(cells, rules, matrix, top)) {
            for value in &values {
                let Op::Text(text) = text_op(value, matrix) else {
                    unreachable!("a value is a text");
                };
                if !text.clip || text.text.trim().is_empty() {
                    continue;
                }
                count += 1;
                let mut cut = |side, by| {
                    cuts.push(Cut {
                        cell: cell.cell.id.clone(),
                        side,
                        by,
                        text: text.text.clone(),
                    });
                };
                match reach_out(&text, fonts) {
                    None => cut("a whole line", f64::INFINITY),
                    Some(out) => {
                        for (side, by) in SIDES.into_iter().zip(out) {
                            if by > HAIRLINE_PT {
                                cut(side, by);
                            }
                        }
                    }
                }
            }
        }
    }
    (cuts, count)
}

/// How a box prints a text: letter by letter, on one line at its size, on one
/// smaller line, or on several lines.
fn print_kind(filled: &FilledSheet, id: &str, size: f64) -> usize {
    let mut cells = filled.papers.iter().flat_map(|paper| &paper.pages);
    let Some(cell) = cells.find_map(|page| page.cells.iter().find(|cell| cell.cell.id == id))
    else {
        return 3;
    };
    match cell.runs.as_slice() {
        [run] if run.slot_index.is_none() => {
            if run.text.text.contains('\n') {
                3
            } else if run.text.size < size - 0.005 {
                2
            } else {
                1
            }
        }
        _ => 0,
    }
}

/// A text box of a form: the key it prints, its cell and the most letters it
/// takes.
struct TextBox {
    key: String,
    cell: String,
    most: usize,
}

fn text_boxes(data: &SheetData) -> Vec<TextBox> {
    const MOST: usize = 240;
    let fields = &crate::long_text_tests::text_fields()[&data.slug];
    let cells = crate::grow_tests::every_cell_key(data);
    let mut boxes: Vec<TextBox> = Vec::new();
    for (cell, key) in cells {
        if let Some(&most) = fields.get(&key)
            && !boxes.iter().any(|known| known.key == key)
        {
            let most = if most == 0 { MOST } else { most.min(MOST) };
            boxes.push(TextBox { key, cell, most });
        }
    }
    boxes
}

/// The sample with a text of `letters` letters in each of `boxes`.
fn with_texts(
    sample: &BTreeMap<String, String>,
    boxes: &[TextBox],
    letters: impl Fn(usize) -> usize,
) -> BTreeMap<String, String> {
    let mut fields = sample.clone();
    for (at, text) in boxes.iter().enumerate() {
        let letters = letters(at).clamp(1, text.most);
        fields.insert(
            text.key.clone(),
            crate::long_text_tests::long_text(at % 1000, letters),
        );
    }
    fields
}

/// For each of `boxes`, the shortest text that no longer prints letter by
/// letter, on one line at its size, and on one line at all: found by filling
/// the form, not from the rules under test.
fn turning_points(
    data: &SheetData,
    sample: &BTreeMap<String, String>,
    boxes: &[TextBox],
) -> Vec<[usize; 3]> {
    let fill = |fields: &BTreeMap<String, String>| {
        crate::fill_sheet(data, fields).expect("a filled sheet")
    };
    let short = fill(&with_texts(sample, boxes, |_| 1));
    let size_of = |id: &str| {
        let mut cells = short.papers.iter().flat_map(|paper| &paper.pages);
        let cell = cells.find_map(|page| page.cells.iter().find(|cell| cell.cell.id == id));
        cell.and_then(|cell| cell.runs.first())
            .filter(|run| run.slot_index.is_none())
            .map_or(0.0, |run| run.text.size)
    };
    let sizes: Vec<f64> = boxes.iter().map(|text| size_of(&text.cell)).collect();
    // (the longest text known to print before the turn, the shortest after)
    let mut turns: Vec<[(usize, usize); 3]> =
        boxes.iter().map(|text| [(0, text.most + 1); 3]).collect();
    loop {
        let next: Vec<Option<usize>> = turns
            .iter()
            .map(|turns| {
                let widest = turns.iter().max_by_key(|(before, after)| after - before)?;
                (widest.1 - widest.0 > 1).then_some((widest.0 + widest.1) / 2)
            })
            .collect();
        if next.iter().all(Option::is_none) {
            break;
        }
        let filled = fill(&with_texts(sample, boxes, |at| next[at].unwrap_or(1)));
        for (at, text) in boxes.iter().enumerate() {
            let Some(letters) = next[at] else {
                continue;
            };
            let kind = print_kind(&filled, &text.cell, sizes[at]);
            for (turn, (before, after)) in turns[at].iter_mut().enumerate() {
                if kind > turn {
                    *after = (*after).min(letters).max(*before + 1);
                } else {
                    *before = (*before).max(letters).min(*after - 1);
                }
            }
        }
    }
    turns
        .into_iter()
        .map(|turns| turns.map(|(_, after)| after))
        .collect()
}

/// What a form is filled with: its name in a fault, and the fields.
type Filling = (String, BTreeMap<String, String>);

/// `digits` nines as pesos and centavos.
fn largest_amount(digits: usize) -> String {
    let mut pesos = String::new();
    for place in (0..digits).rev() {
        pesos.push('9');
        if place > 0 && place % 3 == 0 {
            pesos.push(',');
        }
    }
    format!("{pesos}.99")
}

/// The keys of the boxes of a form that print an amount.
fn amount_keys(data: &SheetData) -> Vec<String> {
    let right: BTreeSet<&str> = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| matches!(&cell.inputs[..], [input] if input.style.align == TextAlign::Right))
        .map(|cell| cell.id.as_str())
        .collect();
    let mut keys: Vec<String> = crate::grow_tests::every_cell_key(data)
        .into_iter()
        .filter(|(cell, key)| crate::fill::is_amount_comb_key(key) || right.contains(cell.as_str()))
        .map(|(_, key)| key)
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// The fillings of one form: every sample as filed; every table with three
/// added rows; every text box with the longest text that prints letter by
/// letter, on one line at its size and on one line at all, and with one letter
/// more; and every amount with one digit, with as many as a line holds, and
/// with the largest there is.
fn fillings(data: &SheetData, samples: &[Filling]) -> Vec<Filling> {
    let mut all = samples.to_vec();
    let sample = &samples[0].1;
    let (rows, _) = crate::grow_tests::added_fields(data, 3, &mut BTreeSet::new());
    let mut grown = sample.clone();
    grown.extend(rows);
    all.push(("three added rows".to_owned(), grown));
    let boxes = text_boxes(data);
    if !boxes.is_empty() {
        let turns = turning_points(data, sample, &boxes);
        for (turn, name) in ["letter boxes", "one line", "one smaller line"]
            .iter()
            .enumerate()
        {
            let full = with_texts(sample, &boxes, |at| turns[at][turn] - 1);
            all.push((format!("{name} just filled"), full));
            let over = with_texts(sample, &boxes, |at| turns[at][turn]);
            all.push((format!("{name} and one letter"), over));
        }
    }
    let amounts = amount_keys(data);
    for (sign, digits) in [
        ("", 1),
        ("-", 7),
        ("", 9),
        ("-", 9),
        ("-", 10),
        ("", 12),
        ("-", 12),
    ] {
        let mut fields = sample.clone();
        for key in &amounts {
            fields.insert(key.clone(), format!("{sign}{}", largest_amount(digits)));
        }
        all.push((format!("{sign}{digits} digits"), fields));
    }
    all
}

/// On all 44 forms, whatever a box holds, short, just filling it, one letter
/// more or the largest amount: the paper has all of it. Every clipped text of
/// a page is among the values looked at.
#[test]
fn no_value_loses_ink_to_its_box() {
    let mut forms: BTreeMap<&str, Vec<Filling>> = BTreeMap::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let samples = forms.entry(sample.slug).or_default();
        samples.push((sample.sample, sample.fields));
    }
    assert_eq!(forms.len(), 44);
    let forms: Vec<_> = forms.into_iter().collect();
    let (next, values, fills) = (
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    );
    // (form, cell, side) -> the worst cut
    let work = || {
        let mut fonts = Fonts::default();
        let mut worst: HashMap<(String, String, &str), (f64, usize, String)> = HashMap::new();
        while let Some((slug, samples)) = forms.get(next.fetch_add(1, Ordering::Relaxed)) {
            let data = crate::embedded_sheet(slug).expect("embedded sheet");
            for (at, (name, fields)) in fillings(&data, samples).iter().enumerate() {
                let filled = crate::fill_sheet(&data, fields).expect("a filled sheet");
                let (cut, count) = cuts(&filled, &mut fonts);
                values.fetch_add(count, Ordering::Relaxed);
                fills.fetch_add(1, Ordering::Relaxed);
                if at == 0 {
                    let ops = super::layout(&filled).expect("pages");
                    let clipped = ops.iter().flat_map(|page| &page.ops).filter(|op| {
                        matches!(op, Op::Text(text) if text.clip && !text.text.trim().is_empty())
                    });
                    assert_eq!(
                        clipped.count(),
                        count,
                        "{name}: a clipped text not looked at"
                    );
                }
                for cut in cut {
                    let seen = worst
                        .entry(((*slug).to_owned(), cut.cell, cut.side))
                        .or_default();
                    seen.1 += 1;
                    if cut.by > seen.0 {
                        (seen.0, seen.2) = (cut.by, format!("{:?} [{name}]", cut.text));
                    }
                }
            }
        }
        worst
    };
    let mut faults: Vec<(f64, String)> = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..3).map(|_| scope.spawn(work)).collect();
        runs.into_iter()
            .flat_map(|run| run.join().unwrap())
            .map(|((slug, cell, side), (by, times, text))| {
                let fault = format!("{slug} {cell}: {side} {by:.2} pt, {times} times, {text}");
                (by, fault)
            })
            .collect()
    });
    faults.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let (values, fills) = (values.into_inner(), fills.into_inner());
    eprintln!("{values} values of {fills} fillings");
    assert!(values > 150_000, "only {values} values");
    assert!(
        faults.is_empty(),
        "{} boxes cut what they hold:\n{}",
        faults.len(),
        faults
            .iter()
            .map(|(_, fault)| fault.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The filer's name on page 2 of 1707, whose row closes on a heavy line inside
/// the box: over two lines or more, its deepest letters keep clear of it.
#[test]
fn a_name_over_lines_keeps_clear_of_the_line_that_closes_its_row() {
    const KEY: &str = "frm1707:txtPg2RegisteredName";
    let data = crate::embedded_sheet("1707-2021").expect("embedded sheet");
    let mut fonts = Fonts::default();
    for lines in 2..6 {
        let name = vec!["SAMPLE TRADING AND MANUFACTURING CO., QUEZON, PHILS., INC. (Q)"; lines];
        let fields = BTreeMap::from([(KEY.to_string(), name.join(" "))]);
        let filled = crate::fill_sheet(&data, &fields).expect("filled sheet");
        let mut pages = filled.papers.iter().flat_map(|paper| &paper.pages);
        let page = pages.nth(1).expect("page 2");
        let cell = page.cells.iter().find(|cell| cell.cell.writer_key == KEY);
        let cell = &cell.expect("the name's box").cell;
        let line = line_under_box(&row_lines(&page.rules), cell).expect("the closing line");
        let ops = crate::layout(&filled).expect("pages")[1].ops.clone();
        let feet: Vec<f64> = (ops.iter())
            .filter_map(|op| match op {
                Op::Text(text) if text.text.contains("QUEZON") => ink_of(text, &mut fonts),
                _ => None,
            })
            .map(|ink| ink[3])
            .collect();
        assert!(!feet.is_empty(), "{lines}: no name");
        let gap = line - feet.into_iter().fold(0.0, f64::max);
        assert!(gap > 0.1, "{lines} times: {gap:.2} pt over the line");
    }
}
