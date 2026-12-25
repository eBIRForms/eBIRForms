//! Filled forms, through `fill_sheet` and `layout`: every single-line,
//! middle-anchored value (on form pages and on flow strips alike) prints on a
//! whole CSS pixel of its frame, and a two-line or wrapped value keeps the
//! place the fill gave it. A row moved clear of the lines over and under its
//! boxes stands less than a pixel from its place on the grid.

use std::collections::{BTreeSet, HashMap};

use bir_sheet::{FilledTextRun, FlowPlacement, Op, PageOps, TextAnchor, TextOp};

const PX_PER_PT: f64 = 4.0 / 3.0;

fn on_grid_kind(anchor: TextAnchor, wrap: bool, text: &str, line_height: f64) -> bool {
    anchor == TextAnchor::Middle
        && !wrap
        && !text.contains('\n')
        && (line_height * PX_PER_PT).floor() > 0.0
}

fn baseline_px(op: &TextOp) -> f64 {
    let (ascent, descent) = if op.face == "Tinos" {
        (1825.0, 443.0)
    } else {
        (1854.0, 434.0)
    };
    (op.anchor_y + op.size * (ascent - descent) / 4096.0) * PX_PER_PT
}

fn runs(cells: &[bir_sheet::FilledCell]) -> impl Iterator<Item = &FilledTextRun> {
    cells.iter().flat_map(|cell| cell.runs.iter())
}

/// The texts of one printed page, by what they say and where their box starts.
fn texts_of(page: &PageOps) -> HashMap<(&str, u64), Vec<&TextOp>> {
    let mut texts: HashMap<_, Vec<_>> = HashMap::new();
    for op in &page.ops {
        if let Op::Text(text) = op {
            let key = (text.text.as_str(), text.box_x.to_bits());
            texts.entry(key).or_default().push(text);
        }
    }
    texts
}

#[test]
fn values_on_pages_and_strips_print_on_whole_pixels_and_two_line_values_keep_their_place() {
    let mut strip_values = 0usize;
    let mut page_values = 0usize;
    let mut two_line = 0usize;
    let mut forms_with_moved_rows: BTreeSet<&str> = BTreeSet::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = bir_sheet::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = bir_sheet::fill_sheet(&sheet, &sample.fields).expect("sample fill");
        let pages = bir_sheet::layout(&filled).expect("layout");
        let printed: Vec<_> = pages.iter().map(texts_of).collect();
        let mut check = |run: &FilledTextRun, page: usize, on_strip: bool| {
            let text = &run.text;
            if text.transform != [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] || text.text.is_empty() {
                return;
            }
            // A box may open up and down to the ink of its value.
            let holds =
                |op: &&TextOp| op.box_y <= text.y && op.box_y + op.h >= text.y + text.h - 1e-6;
            let same: Vec<&TextOp> = printed[page]
                .get(&(text.text.as_str(), text.x.to_bits()))
                .map(|ops| ops.iter().copied().filter(holds).collect())
                .unwrap_or_default();
            assert!(
                !same.is_empty(),
                "{}: run {:?} not painted",
                sample.sample,
                text.id
            );
            if on_grid_kind(text.anchor, text.wrap, &text.text, text.line_height) {
                for op in same {
                    let px = baseline_px(op);
                    if (px - px.round()).abs() >= 1e-6 {
                        forms_with_moved_rows.insert(sample.slug);
                    }
                    // The print engine centres the line box with rounded font
                    // metrics (up to a pixel from geometric centring), then
                    // the grid rounds to a whole pixel (less than one more).
                    assert!(
                        (op.anchor_y - text.anchor_y).abs() * PX_PER_PT < 2.0,
                        "{}: value {:?} moved two pixels or more: {} -> {}",
                        sample.sample,
                        text.id,
                        text.anchor_y,
                        op.anchor_y
                    );
                }
                if on_strip {
                    strip_values += 1;
                } else {
                    page_values += 1;
                }
            } else if text.text.contains('\n') || text.wrap {
                assert!(
                    same.iter().any(|op| op.anchor_y == text.anchor_y),
                    "{}: two-line value {:?} moved",
                    sample.sample,
                    text.id
                );
                two_line += 1;
            }
        };
        // A paper prints its form pages, then the strips that have a page.
        let mut next = 0;
        for paper in &filled.papers {
            let first = next;
            for page in &paper.pages {
                runs(&page.cells).for_each(|run| check(run, next, false));
                next += 1;
            }
            for strip in &paper.strips {
                let over = match strip.placement {
                    FlowPlacement::Overlay { page_index } => Some(first + page_index),
                    _ => None,
                };
                runs(&strip.cells).for_each(|run| check(run, over.unwrap_or(next), true));
                next += usize::from(over.is_none());
            }
        }
        assert_eq!(next, pages.len(), "{}: pages looked at", sample.sample);
    }
    // Off the grid stand only the rows moved clear of the lines over and under
    // them (`ops::row_line_clearance_tests` names each with its move).
    assert_eq!(
        forms_with_moved_rows.into_iter().collect::<Vec<_>>(),
        ["1801-2018", "2307-2018", "2550m-2007", "2550q-2024"],
        "forms with a value off the pixel grid"
    );
    assert!(
        page_values > 1000,
        "{page_values} values on pages, {strip_values} on strips"
    );
    assert!(two_line > 0, "no sample prints a two-line value");
}
