//! Tick boxes that BIR's page shows as a picture in the middle of its words.
//!
//! A frozen page keeps the picture and has no input at its place, so an answer
//! for it would print nowhere. The sheet gives each of them a cell of its own.

use super::conversion_error;
use crate::SheetDataError;
use crate::model::{CellData, WriterCellsData, XboxJoin};

/// One such box. It stands in the row of `beside`, the other tick box of its
/// item, and has that one's size and X.
struct DrawnBox {
    slug: &'static str,
    page: usize,
    /// The cell of the row's words, which the box parts in two.
    words: &'static str,
    beside: &'static str,
    /// The left edge of its cell: the picture's middle, less half of `beside`.
    x: f64,
    writer_key: &'static str,
    printed: &'static str,
}

const DRAWN_BOXES: &[DrawnBox] = &[DrawnBox {
    slug: "1702mx-2018c",
    page: 1,
    words: "p1c162",
    beside: "p1c56",
    x: 126.26,
    writer_key: "frm1702MX:rdoPg1Pt1I13MethodOfDeducItemized",
    printed: "13 Method of Deduction Itemized Deduction",
}];

impl DrawnBox {
    fn id(&self) -> String {
        format!("{}b", self.words)
    }
}

/// Joins every drawn box of a form to its answer.
pub(super) fn join(slug: &str, data: &mut WriterCellsData) {
    for drawn in DRAWN_BOXES.iter().filter(|drawn| drawn.slug == slug) {
        data.xbox_joins.push(XboxJoin {
            writer_key: drawn.writer_key.to_string(),
            html_ids: vec![drawn.id()],
            catalog_id: None,
            printed: Some(drawn.printed.to_string()),
            reason: Some("the box BIR's page shows as a picture".to_string()),
        });
        for row in &mut data.not_joined {
            row.writer_keys.retain(|key| key != drawn.writer_key);
        }
    }
    data.not_joined.retain(|row| !row.writer_keys.is_empty());
}

/// Puts the cells of a page's drawn boxes into its rows, each with a cell for
/// the words behind it. `next` is the first free place in the page's order.
pub(super) fn place(
    slug: &str,
    page: usize,
    cells: &mut Vec<CellData>,
    next: u32,
) -> Result<(), SheetDataError> {
    let drawn = DRAWN_BOXES
        .iter()
        .filter(|drawn| drawn.slug == slug && drawn.page == page);
    for (drawn, index) in drawn.zip(next..) {
        let find = |id: &str| {
            cells
                .iter()
                .position(|cell| cell.id == id)
                .ok_or_else(|| conversion_error(format!("{slug}: no cell {id} for a drawn box")))
        };
        let at = find(drawn.words)?;
        let mut tick = cells[find(drawn.beside)?].clone();
        let hundredths = |value: f64| (value * 100.0).round() / 100.0;
        tick.id = drawn.id();
        tick.field_name.clone_from(&tick.id);
        tick.writer_key = drawn.writer_key.to_string();
        tick.x = drawn.x;
        for input in &mut tick.inputs {
            input.id = format!("{}-i", tick.id);
            input.name.clone_from(&tick.id);
            input.source_index = Some(index);
        }
        let mut behind = cells[at].clone();
        let end = behind.x + behind.w;
        behind.id = format!("{}c", drawn.words);
        behind.x = hundredths(tick.x + tick.w);
        behind.w = hundredths(end - behind.x);
        cells[at].w = hundredths(tick.x - cells[at].x);
        cells.splice(at + 1..at + 1, [tick, behind]);
    }
    Ok(())
}
