//! Comb slots stand on the divisions the form draws.
//!
//! A comb is a box the form divides into one division for each character, by
//! a short mark that rises from its bottom line between two divisions. The
//! slots of a comb are the form's input boxes; where those stand beside the
//! drawn marks, a character printed in the middle of its slot is off the
//! middle of its division. This module reads the divisions from the rules of
//! the page, and the converter puts a comb that stands off them back on them.

use crate::model::{CellData, CombSlotData, RuleData};

/// The most the middle of a slot may stand from the middle of the division
/// the form draws for it, in points on paper.
pub(crate) const SLOT_OFF_DIVISION_PT: f64 = 0.3;
/// The widest a division mark or the edge of a box is drawn, in sheet units.
const MARK_MAX_WIDTH: f64 = 2.5;
/// The shortest a division mark is drawn.
const MARK_MIN_HEIGHT: f64 = 1.5;
/// How far a mark may stand from the slot boundary it draws, as a share of
/// the comb's pitch.
const MARK_REACH: f64 = 0.25;
/// Marks whose middles are no further apart than this are one mark.
const ONE_MARK: f64 = 0.4;
/// How far above a comb's box its marks are looked for.
const MARK_ABOVE: f64 = 1.0;
/// How far below a comb's box its marks are looked for.
const MARK_BELOW: f64 = 2.5;
/// The least of a mark's height that lies beside its comb.
const MARK_BESIDE: f64 = 1.0;
/// The slots of one row of a comb share one top to within this.
const ONE_ROW: f64 = 0.03;

/// A vertical mark of a page as `[x0, x1, y0, y1]`.
pub(crate) type Mark = [f64; 4];

/// The vertical marks of a page: its dark, filled, upright rectangles no
/// wider than the edge of a box.
pub(crate) fn vertical_marks(rules: &[RuleData]) -> Vec<Mark> {
    rules
        .iter()
        .filter_map(|rule| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            let m = rect.matrix;
            let dark =
                crate::ops::rgb(&rect.fill).is_some_and(|[r, g, b]| r < 128 && g < 128 && b < 128);
            if !dark || m[1] != 0.0 || m[2] != 0.0 {
                return None;
            }
            let (xa, xb) = (m[0] * rect.x + m[4], m[0] * (rect.x + rect.w) + m[4]);
            let (ya, yb) = (m[3] * rect.y + m[5], m[3] * (rect.y + rect.h) + m[5]);
            let mark = [xa.min(xb), xa.max(xb), ya.min(yb), ya.max(yb)];
            (mark[1] - mark[0] <= MARK_MAX_WIDTH && mark[3] - mark[2] >= MARK_MIN_HEIGHT)
                .then_some(mark)
        })
        .collect()
}

/// The lines that divide a comb, from its left edge to its right edge, where
/// the form draws exactly one mark at every boundary of its slots: the inner
/// face of the box's edge at either end and the middle of each mark between.
/// `None` for a comb the form does not mark that way, whose slots stay where
/// they are.
pub(crate) fn drawn_divisions(cell: &CellData, marks: &[Mark]) -> Option<Vec<f64>> {
    let slots = &cell.comb_slots;
    let (first, last) = (slots.first()?, slots.last()?);
    if slots.len() < 2 || slots.iter().any(|slot| (slot.y - first.y).abs() > ONE_ROW) {
        return None;
    }
    let pitch = (last.x - first.x) / (slots.len() - 1) as f64;
    if pitch.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    let (top, bottom) = (cell.y - MARK_ABOVE, cell.y + cell.h + MARK_BELOW);
    let beside: Vec<&Mark> = marks
        .iter()
        .filter(|mark| mark[3].min(bottom) - mark[2].max(top) > MARK_BESIDE)
        .collect();
    let mut boundaries = Vec::with_capacity(slots.len() + 1);
    boundaries.push(first.x);
    boundaries.extend(
        slots
            .windows(2)
            .map(|pair| f64::midpoint(pair[0].x + pair[0].w, pair[1].x)),
    );
    boundaries.push(last.x + last.w);
    let end = boundaries.len() - 1;
    boundaries
        .iter()
        .enumerate()
        .map(|(at, boundary)| {
            let mut drawn: Option<(f64, f64)> = None;
            for mark in &beside {
                let middle = f64::midpoint(mark[0], mark[1]);
                if (middle - boundary).abs() > MARK_REACH * pitch {
                    continue;
                }
                drawn = match drawn {
                    None => Some((mark[0], mark[1])),
                    Some((x0, x1)) if (middle - f64::midpoint(x0, x1)).abs() <= ONE_MARK => {
                        Some((x0.min(mark[0]), x1.max(mark[1])))
                    }
                    Some(_) => return None,
                };
            }
            let (x0, x1) = drawn?;
            Some(if at == 0 {
                x1
            } else if at == end {
                x0
            } else {
                f64::midpoint(x0, x1)
            })
        })
        .collect()
}

/// The furthest the middle of a slot stands from the middle of its division,
/// in sheet units.
pub(crate) fn off_divisions(slots: &[CombSlotData], divisions: &[f64]) -> f64 {
    slots
        .iter()
        .zip(divisions.windows(2))
        .map(|(slot, division)| {
            (slot.x + slot.w / 2.0 - f64::midpoint(division[0], division[1])).abs()
        })
        .fold(0.0, f64::max)
}

/// The middle value of a list, as the sheet checks read a comb's pitch.
#[cfg(feature = "convert")]
fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    match values.len() {
        0 => None,
        len if len % 2 == 1 => Some(values[middle]),
        _ => Some(f64::midpoint(values[middle - 1], values[middle])),
    }
}

/// Puts every comb of a page whose slots stand off the divisions the form
/// draws for them on those divisions: each slot in the middle of its
/// division, narrower than it by the gap the comb keeps between two slots.
/// A comb the form draws no such marks for and a comb that stands on its
/// marks stay as they are. `scale` is the points on paper of one sheet unit.
/// Returns the ids of the combs it moved.
#[cfg(feature = "convert")]
pub(crate) fn put_combs_on_drawn_marks(
    cells: &mut [CellData],
    rules: &[RuleData],
    scale: f64,
) -> Vec<String> {
    let hundredths = |value: f64| (value * 100.0).round() / 100.0;
    let marks = vertical_marks(rules);
    let mut moved = Vec::new();
    for cell in cells {
        let Some(divisions) = drawn_divisions(cell, &marks) else {
            continue;
        };
        if off_divisions(&cell.comb_slots, &divisions) * scale <= SLOT_OFF_DIVISION_PT {
            continue;
        }
        let gap = median(
            cell.comb_slots
                .windows(2)
                .map(|pair| pair[1].x - (pair[0].x + pair[0].w))
                .collect(),
        )
        .unwrap_or(0.0)
        .max(0.0);
        if divisions
            .windows(2)
            .any(|division| division[1] - division[0] <= gap)
        {
            continue;
        }
        for (slot, division) in cell.comb_slots.iter_mut().zip(divisions.windows(2)) {
            slot.x = hundredths(division[0] + gap / 2.0);
            slot.w = hundredths(division[1] - division[0] - gap);
        }
        let pitch = median(
            cell.comb_slots
                .windows(2)
                .map(|pair| pair[1].x - pair[0].x)
                .collect(),
        );
        if let (Some(comb), Some(pitch)) = (cell.comb.as_mut(), pitch) {
            comb.pitch = hundredths(pitch);
        }
        moved.push(cell.id.clone());
    }
    moved
}

/// The middle of the advance of a run's one character, where the painters
/// set it, in sheet units.
#[cfg(test)]
pub(crate) fn character_middle(text: &crate::model::TextData) -> f64 {
    use crate::metrics::{Face, TextMeasure};
    use crate::model::TextAlign;

    let face = Face::of_name(&text.face);
    let measure = TextMeasure {
        face,
        word_spacing_pt: text.word_spacing,
        letter_spacing_pt: text.letter_spacing,
    };
    let width = measure.width(&text.text, text.size);
    let start = match text.align {
        TextAlign::Center => text.x + (text.w - width) / 2.0,
        TextAlign::Right => text.x + text.w - width,
        TextAlign::Left | TextAlign::Justify => text.x,
    };
    start + face.ems(&text.text) * text.size / 2.0
}

#[cfg(test)]
mod tests {
    //! Every committed form: a comb the form marks at every boundary of its
    //! slots stands on those marks, and through the print-map samples each
    //! character of such a comb prints in the middle of its division.
    use std::collections::BTreeSet;

    use super::*;

    /// The most the middle of a printed character may stand from the middle
    /// of its division, in points on paper.
    const CHARACTER_OFF_DIVISION_PT: f64 = 0.3;

    #[test]
    fn every_marked_comb_stands_on_its_divisions() {
        let mut marked = 0_usize;
        let mut forms: BTreeSet<&str> = BTreeSet::new();
        let mut failures = Vec::new();
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            for (paper_at, paper) in sheet.papers.iter().enumerate() {
                for (page_at, page) in paper.pages.iter().enumerate() {
                    let marks = vertical_marks(&page.rules);
                    for cell in &page.cells {
                        let Some(divisions) = drawn_divisions(cell, &marks) else {
                            continue;
                        };
                        marked += 1;
                        forms.insert(slug);
                        let off = off_divisions(&cell.comb_slots, &divisions) * page.transform[0];
                        if off > SLOT_OFF_DIVISION_PT {
                            failures.push(format!(
                                "{slug} paper {paper_at} page {page_at} {}: {off:.2} pt",
                                cell.id
                            ));
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} combs stand off the divisions the form draws:\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert_eq!(forms.len(), 44, "forms with marked combs: {forms:?}");
        assert_eq!(marked, 3969, "combs the form marks at every boundary");
    }

    /// A box that takes one character (no comb divisions, one input of
    /// length one: a rate's tenths, a year's digits, an attachment count)
    /// prints it in the box's middle, on every form.
    #[test]
    fn every_one_character_box_prints_its_character_in_the_middle() {
        let mut boxes = 0_usize;
        let mut failures = Vec::new();
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            let one_character = |cell: &crate::CellData| {
                cell.comb_slots.is_empty()
                    && !cell.writer_key.is_empty()
                    && cell.inputs.len() == 1
                    && cell.inputs[0].max_length == Some(1)
            };
            let fields: std::collections::BTreeMap<String, String> = sheet
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .filter(|cell| one_character(cell))
                .map(|cell| (cell.writer_key.clone(), "8".to_string()))
                .collect();
            if fields.is_empty() {
                continue;
            }
            let filled = crate::fill_sheet(&sheet, &fields).expect("fill");
            for paper in &filled.papers {
                for page in &paper.pages {
                    for cell in page.cells.iter().filter(|cell| one_character(&cell.cell)) {
                        for run in cell.runs.iter().filter(|run| run.text.text == "8") {
                            boxes += 1;
                            // The middle of the box, or of the writing line the
                            // character is set on inside a wider box.
                            let inset_left = run.text.x - cell.cell.x;
                            let inset_right = cell.cell.x + cell.cell.w - run.text.x - run.text.w;
                            let on_line = inset_left.max(inset_right) >= 3.0;
                            let middle = if on_line {
                                run.text.x + run.text.w / 2.0
                            } else {
                                cell.cell.x + cell.cell.w / 2.0
                            };
                            let off = (character_middle(&run.text) - middle) * page.transform[0];
                            if off.abs() > CHARACTER_OFF_DIVISION_PT {
                                failures.push(format!(
                                    "{slug} {}: {off:+.2} pt (text x {:.2} w {:.2} {:?}, box x {:.2} w {:.2})",
                                    cell.cell.id,
                                    run.text.x,
                                    run.text.w,
                                    run.text.align,
                                    cell.cell.x,
                                    cell.cell.w
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} one-character boxes print off their middle:\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert_eq!(boxes, 35, "one-character boxes measured");
    }

    /// The two digits of an attachment count stand in the middle of their
    /// boxes, on one line and in one size, on every form that prints it over
    /// two boxes.
    #[test]
    fn both_digits_of_an_attachment_count_stand_in_the_middle_of_their_boxes() {
        let keys = ["derived:attachments_tens", "derived:attachments_units"];
        let mut forms = Vec::new();
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("sheet");
            let has = |key: &str| {
                sheet
                    .papers
                    .iter()
                    .flat_map(|paper| &paper.pages)
                    .flat_map(|page| &page.cells)
                    .any(|cell| cell.writer_key == key)
            };
            if !keys.iter().any(|key| has(key)) {
                continue;
            }
            forms.push(slug.to_string());
            let fields = keys
                .iter()
                .map(|key| (key.to_string(), "8".to_string()))
                .collect();
            let filled = crate::fill_sheet(&sheet, &fields).expect("fill");
            let mut set = Vec::new();
            for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
                for cell in &page.cells {
                    if !keys.contains(&cell.cell.writer_key.as_str()) {
                        continue;
                    }
                    let [run] = cell.runs.as_slice() else {
                        panic!("{slug} {}: {} runs", cell.cell.id, cell.runs.len());
                    };
                    let middle = cell.cell.x + cell.cell.w / 2.0;
                    let off = (character_middle(&run.text) - middle) * page.transform[0];
                    assert!(
                        off.abs() <= CHARACTER_OFF_DIVISION_PT,
                        "{slug} {}: {off:+.2} pt off its middle",
                        cell.cell.id
                    );
                    set.push((run.text.y, run.text.size));
                }
            }
            assert_eq!(set.len(), 2, "{slug}");
            assert_eq!(set[0], set[1], "{slug}: one line, one size");
        }
        assert_eq!(forms, ["1701-2018", "1701a-2018", "1701ms-2024"]);
    }

    #[test]
    fn every_comb_character_prints_in_the_middle_of_its_division() {
        let mut characters = 0_usize;
        let mut named: BTreeSet<&str> = BTreeSet::new();
        let mut failures = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
            for paper in &filled.papers {
                for page in &paper.pages {
                    let marks = vertical_marks(&page.rules);
                    for cell in &page.cells {
                        let Some(divisions) = drawn_divisions(&cell.cell, &marks) else {
                            continue;
                        };
                        for run in &cell.runs {
                            let Some(division) = run.slot_index.and_then(|slot| {
                                let slot = slot as usize;
                                divisions.get(slot..slot + 2)
                            }) else {
                                continue;
                            };
                            if run.text.text.trim().chars().count() != 1
                                || run.text.text.chars().count() != 1
                            {
                                continue;
                            }
                            characters += 1;
                            if sample.slug == "2200t-2020"
                                && matches!(cell.cell.id.as_str(), "p1c1021" | "p1c1022")
                            {
                                named.insert(match cell.cell.id.as_str() {
                                    "p1c1021" => "contact number",
                                    _ => "e-mail",
                                });
                            }
                            let off = (character_middle(&run.text)
                                - f64::midpoint(division[0], division[1]))
                                * page.transform[0];
                            if off.abs() > CHARACTER_OFF_DIVISION_PT {
                                failures.push(format!(
                                    "{} {} {:?}: {off:+.2} pt",
                                    sample.sample, cell.cell.id, run.text.text
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {characters} comb characters print off the middle of their division:\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert_eq!(
            named.into_iter().collect::<Vec<_>>(),
            ["contact number", "e-mail"],
            "the 2200T combs a sample fills"
        );
        assert_eq!(characters, 33912, "comb characters measured");
    }
}
