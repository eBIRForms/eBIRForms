//! One cell for each tick box.
//!
//! The frozen page lays the two tick boxes of a question in one cell, and its
//! joins name each box by its input. A cell leads to one field of the form, so
//! the sheet parts it where the second box starts: each box has a cell with
//! its own key, and its X prints where it did.

use std::collections::BTreeMap;

use super::hundredths;
use crate::model::{CellData, CellHitBox, InputData, XboxJoin};

/// Parts every cell of a page that holds two tick boxes.
pub(super) fn part(cells: &mut Vec<CellData>, ticks: &[XboxJoin]) {
    let keys: BTreeMap<&str, &str> = ticks
        .iter()
        .flat_map(|join| {
            let ids = join.html_ids.iter().map(String::as_str);
            ids.map(move |id| (id, join.writer_key.as_str()))
        })
        .collect();
    let mut index = 0;
    while index < cells.len() {
        if let Some(parts) = parted(&cells[index], &keys) {
            cells.splice(index..=index, parts);
        }
        index += 1;
    }
}

/// The two cells of a cell with two tick boxes, in the order they are read.
fn parted(cell: &CellData, keys: &BTreeMap<&str, &str>) -> Option<[CellData; 2]> {
    let [one, other] = cell.inputs.as_slice() else {
        return None;
    };
    let key = |input: &InputData| keys.get(input.id.as_str()).map(|key| (*key).to_string());
    let of = |input: &InputData| {
        let [top, right, bottom, left] = input.inset;
        CellHitBox {
            x: cell.x + left,
            y: cell.y + top,
            w: cell.w - left - right,
            h: cell.h - top - bottom,
        }
    };
    let (a, b) = (of(one), of(other));
    let beside = a.x + a.w <= b.x || b.x + b.w <= a.x;
    let in_order = if beside { a.x < b.x } else { a.y < b.y };
    let (first, second) = if in_order { (one, other) } else { (other, one) };
    let start = of(second);
    let (mut before, mut after) = (cell.clone(), cell.clone());
    after.id.push('b');
    after.field_name.clone_from(&after.id);
    if beside {
        before.w = hundredths(start.x - cell.x);
        after.x = hundredths(start.x);
        after.w = hundredths(cell.w - before.w);
    } else {
        before.h = hundredths(start.y - cell.y);
        after.y = hundredths(start.y);
        after.h = hundredths(cell.h - before.h);
    }
    for (part, input) in [(&mut before, first), (&mut after, second)] {
        let own = of(input);
        let mut input = input.clone();
        input.name.clone_from(&part.id);
        input.inset = [
            own.y - part.y,
            part.x + part.w - own.x - own.w,
            part.y + part.h - own.y - own.h,
            own.x - part.x,
        ]
        .map(hundredths);
        part.writer_key = key(&input)?;
        part.hit_box = Some(own);
        part.inputs = vec![input];
    }
    Some([before, after])
}
