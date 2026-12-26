//! Boxes and blanks of BIR's page that its frozen page gives no answer.
//!
//! It has no input for a tick box drawn as a picture and for a blank among the
//! words, and it names no answer for a few boxes it has. A value for one of
//! them would print nowhere, and the box would lead to no field. The sheet
//! gives each drawn one a cell of its own, exactly as large as the page draws
//! it, and the cells around it end at its edges.

use super::{conversion_error, hundredths};
use crate::SheetDataError;
use crate::model::{CellData, TextJoin, WriterCellsData, XboxJoin};

/// The boxes the page has and names no answer for: form, cell, print key and
/// what is printed at them.
const NAMED_BOXES: &[(&str, &str, &str, &str)] = &[
    (
        "1701ms-2024",
        "p1c286",
        "frm1701MS:printedName",
        "33 Printed Name and Signature of Taxpayer/Authorized Representative",
    ),
    (
        "1702mx-2018c",
        "p1c17",
        "derived:atc_description",
        "5 ATC, other code: its description",
    ),
    (
        "1702rt-2018c",
        "p1c17",
        "derived:atc_description",
        "5 ATC, other code: its description",
    ),
    (
        "2550m-2007",
        "p1c23",
        "derived:line:tax_relief_specify",
        "11 If yes, specify",
    ),
    (
        "2550m-2007",
        "p2c153",
        "derived:sched1_industry1",
        "Schedule 1 Industries Covered by VAT, row 1",
    ),
    (
        "2550m-2007",
        "p2c0",
        "derived:sched1_industry2",
        "Schedule 1 Industries Covered by VAT, row 2",
    ),
    (
        "2550m-2007",
        "p2c4",
        "derived:sched1_industry3",
        "Schedule 1 Industries Covered by VAT, row 3",
    ),
    (
        "2550m-2007",
        "p2c8",
        "derived:sched1_industry4",
        "Schedule 1 Industries Covered by VAT, row 4",
    ),
];

/// What goes in a [`DrawnBox`].
#[derive(Clone, Copy)]
enum Takes {
    Tick,
    Text,
}

/// A box or blank the page only draws.
struct DrawnBox {
    slug: &'static str,
    page: usize,
    /// Its cell: the one it stands in, and a letter.
    id: &'static str,
    /// Its left and top edge, its width and its height.
    at: [f64; 4],
    /// The cell of the page whose value it is set like.
    like: &'static str,
    takes: Takes,
    writer_key: &'static str,
    printed: &'static str,
}

const DRAWN_BOXES: &[DrawnBox] = &[
    DrawnBox {
        slug: "1702mx-2018c",
        page: 1,
        id: "p1c162b",
        at: [126.26, 385.08, 13.4, 12.0],
        like: "p1c56",
        takes: Takes::Tick,
        writer_key: "frm1702MX:rdoPg1Pt1I13MethodOfDeducItemized",
        printed: "13 Method of Deduction Itemized Deduction",
    },
    // Item 34 "TIN of Authorized Representative": the right part of the white
    // row over the words of Items 33 and 34.
    DrawnBox {
        slug: "1701ms-2024",
        page: 1,
        id: "p1c286b",
        at: [332.1, 729.08, 129.36, 19.54],
        like: "p1c286",
        takes: Takes::Text,
        writer_key: "frm1701MS:authorizeRepresentative",
        printed: "34 TIN of Authorized Representative",
    },
    // The "Amount of Input Tax not directly attributable" of Schedules 4 and
    // 5: a line to write on.
    DrawnBox {
        slug: "2550m-2007",
        page: 2,
        id: "p2c217b",
        at: [337.08, 525.84, 130.32, 10.08],
        like: "p2c2",
        takes: Takes::Text,
        writer_key: "txtInputTaxnotDirectSched4",
        printed: "Schedule 4 Amount of Input Tax not directly attributable",
    },
    DrawnBox {
        slug: "2550m-2007",
        page: 2,
        id: "p2c223b",
        at: [337.08, 611.76, 130.32, 10.08],
        like: "p2c2",
        takes: Takes::Text,
        writer_key: "txtAmountInputnotDirectSched5",
        printed: "Schedule 5 Amount of Input Tax not directly attributable",
    },
    // Schedule 2's "VAT Exempt Sale / Total Sales X Amount of Input Tax not
    // directly attributable": a blank over the line of the fraction, one
    // under it, and one with a line of its own.
    DrawnBox {
        slug: "2550q-2024",
        page: 2,
        id: "p2c254b",
        at: [112.93, 793.57, 74.8, 8.85],
        like: "p2c187",
        takes: Takes::Text,
        writer_key: "frm2550qv2024:sched2VatExemptSale",
        printed: "Schedule 2 VAT Exempt Sale, amount",
    },
    DrawnBox {
        slug: "2550q-2024",
        page: 2,
        id: "p2c256b",
        at: [112.93, 802.42, 74.8, 8.95],
        like: "p2c187",
        takes: Takes::Text,
        writer_key: "frm2550qv2024:sched2TotalSales",
        printed: "Schedule 2 Total Sales, amount",
    },
    DrawnBox {
        slug: "2550q-2024",
        page: 2,
        id: "p2c254c",
        at: [353.45, 798.28, 87.63, 8.02],
        like: "p2c187",
        takes: Takes::Text,
        writer_key: "frm2550qv2024:sched2AmountInputTax",
        printed: "Schedule 2 Amount of Input Tax not directly attributable",
    },
];

fn drawn_in(slug: &str) -> impl Iterator<Item = &'static DrawnBox> + use<'_> {
    DRAWN_BOXES.iter().filter(move |drawn| drawn.slug == slug)
}

/// Joins every such box of a form to its answer.
pub(super) fn join(slug: &str, data: &mut WriterCellsData) {
    let text = |id: &str, writer_key: &str, printed: &str, reason: &str| TextJoin {
        writer_key: writer_key.to_string(),
        html_ids: vec![id.to_string()],
        catalog_id: None,
        printed: Some(printed.to_string()),
        reason: Some(reason.to_string()),
    };
    let named = NAMED_BOXES.iter().filter(|(form, ..)| *form == slug);
    for (_, id, writer_key, printed) in named {
        let reason = "the box BIR's page has and names no answer for";
        data.joins.push(text(id, writer_key, printed, reason));
        data.not_joined_cells.retain(|row| row.html_id != *id);
        leave_out(data, writer_key);
    }
    for drawn in drawn_in(slug) {
        match drawn.takes {
            Takes::Tick => data.xbox_joins.push(XboxJoin {
                writer_key: drawn.writer_key.to_string(),
                html_ids: vec![drawn.id.to_string()],
                catalog_id: None,
                printed: Some(drawn.printed.to_string()),
                reason: Some("the box BIR's page shows as a picture".to_string()),
            }),
            Takes::Text => {
                let reason = "the blank BIR's page draws among its words";
                let join = text(drawn.id, drawn.writer_key, drawn.printed, reason);
                data.joins.push(join);
            }
        }
        leave_out(data, drawn.writer_key);
    }
}

/// Takes a key that prints now out of the list of those that do not.
fn leave_out(data: &mut WriterCellsData, writer_key: &str) {
    for row in &mut data.not_joined {
        row.writer_keys.retain(|key| key != writer_key);
    }
    data.not_joined.retain(|row| !row.writer_keys.is_empty());
}

/// Puts the cells of a page's drawn boxes into it, each behind the cell of the
/// words it stands in. `next` is the first free place in the page's order.
pub(super) fn place(
    slug: &str,
    page: usize,
    cells: &mut Vec<CellData>,
    next: u32,
) -> Result<(), SheetDataError> {
    let drawn: Vec<_> = drawn_in(slug).filter(|drawn| drawn.page == page).collect();
    for (own, index) in drawn.iter().zip(next..) {
        let of = |id: &str, cells: &[CellData]| {
            let at = cells.iter().position(|cell| cell.id == id);
            at.ok_or_else(|| conversion_error(format!("{slug}: no cell {id} for a drawn box")))
        };
        let mut cell = cells[of(own.like, cells)?].clone();
        cell.id = own.id.to_string();
        cell.field_name.clone_from(&cell.id);
        cell.writer_key = own.writer_key.to_string();
        [cell.x, cell.y, cell.w, cell.h] = own.at;
        for input in &mut cell.inputs {
            input.id = format!("{}-i", cell.id);
            input.name.clone_from(&cell.id);
            input.source_index = Some(index);
        }
        clear(slug, cells, own.at)?;
        let mut at = of(base(own.id), cells)? + 1;
        while cells
            .get(at)
            .is_some_and(|cell| drawn.iter().any(|other| other.id == cell.id))
        {
            at += 1;
        }
        cells.insert(at, cell);
    }
    Ok(())
}

/// The least a cell reaches into a drawn box, and a part of it measures.
const PART_MIN: f64 = 0.5;

/// Takes the rectangle `at` out of the cells it lies in: one of words leaves
/// its parts over it, left and right of it, and under it, one of a value the
/// single part beside it.
fn clear(slug: &str, cells: &mut Vec<CellData>, at: [f64; 4]) -> Result<(), SheetDataError> {
    let [left, top, width, height] = at;
    let (right, foot) = (left + width, top + height);
    let mut index = 0;
    while index < cells.len() {
        let cell = &cells[index];
        let (x0, y0, x1, y1) = (cell.x, cell.y, cell.x + cell.w, cell.y + cell.h);
        let (from, to) = (y0.max(top), y1.min(foot));
        if to - from < PART_MIN || x1.min(right) - x0.max(left) < PART_MIN {
            index += 1;
            continue;
        }
        let parts: Vec<[f64; 4]> = [
            [x0, y0, x1, from],
            [x0, from, left, to],
            [right, from, x1, to],
            [x0, to, x1, y1],
        ]
        .into_iter()
        .filter(|[x0, y0, x1, y1]| x1 - x0 >= PART_MIN && y1 - y0 >= PART_MIN)
        .collect();
        let words = cell.inputs.is_empty() && cell.comb_slots.is_empty();
        if !words && parts.len() != 1 {
            let id = &cell.id;
            return Err(conversion_error(format!("{slug}: a drawn box parts {id}")));
        }
        let whole = cells.remove(index);
        for [x0, y0, x1, y1] in parts {
            let part = CellData {
                id: free_id(slug, cells, &whole.id),
                x: hundredths(x0),
                y: hundredths(y0),
                w: hundredths(x1 - x0),
                h: hundredths(y1 - y0),
                ..whole.clone()
            };
            cells.insert(index, part);
            index += 1;
        }
    }
    Ok(())
}

/// The id of the cell a part or a drawn box is named after.
fn base(id: &str) -> &str {
    id.trim_end_matches(|letter: char| letter.is_ascii_lowercase())
}

/// `id` itself, or else its cell's with the first letter no other cell has.
fn free_id(slug: &str, cells: &[CellData], id: &str) -> String {
    let free = |id: &String| {
        cells.iter().all(|cell| cell.id != *id) && drawn_in(slug).all(|drawn| drawn.id != *id)
    };
    let lettered = ('b'..='z').map(|letter| format!("{}{letter}", base(id)));
    std::iter::once(id.to_string())
        .chain(lettered)
        .find(free)
        .unwrap_or_else(|| format!("{id}-{}", cells.len()))
}
