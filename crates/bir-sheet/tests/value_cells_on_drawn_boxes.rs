//! Every value cell of every committed sheet lies on the box the sheet
//! draws for it. This is the sheet-data equivalent of the frozen-HTML SVG
//! test: black rectangles are structural rules; grey and white fills outline
//! boxes and hand-corrected comb slots.

mod support;

use std::collections::BTreeSet;

use bir_sheet::{CellData, RuleData, SheetData};
use support::sheet_data;

const TOL: f64 = 2.0;
const TICKS: f64 = 0.6;

/// Value cells a little off their drawn boxes whose values still print fully
/// inside the box, kept exact as in the HTML oracle test, and those the page
/// draws no whole box for: the tick box of 1702-MX that BIR's page shows as a
/// picture, 1701-MS Items 33 and 34, which share one white row, and the
/// amounts of 2550-M Schedules 4 and 5, which stand on a line.
const KNOWN: &[(&str, &str)] = &[
    ("1701ms-2024", "p1c286"),
    ("1701ms-2024", "p1c286b"),
    ("1702mx-2018c", "p1c162b"),
    ("1707-2021", "p1c217"),
    ("2550m-2007", "p2c217b"),
    ("2550m-2007", "p2c223b"),
];

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

struct Tile {
    id: String,
    rect: Rect,
}

struct Edge {
    at: f64,
    half: f64,
    from: f64,
    to: f64,
}

struct Cell {
    id: String,
    comb: bool,
    rect: Rect,
    slot_lefts: Vec<f64>,
    self_boxed: bool,
    own_ticks: Vec<f64>,
}

type Page = (Vec<Edge>, Vec<Edge>, Vec<Cell>, Vec<Tile>);

fn black(fill: &str) -> bool {
    matches!(fill, "#000" | "#000000" | "black")
}

fn joined_cell_ids(data: &SheetData) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for join in &data.writer_cells.joins {
        ids.extend(join.html_ids.iter().cloned());
    }
    for join in &data.writer_cells.money_joins {
        for cells in &join.cells {
            ids.insert(cells.peso_html_id.clone());
            ids.extend(cells.cent_html_id.iter().cloned());
            ids.extend(cells.decimal_html_id.iter().cloned());
        }
    }
    for join in &data.writer_cells.peso_joins {
        ids.extend(join.html_ids.iter().cloned());
    }
    for join in &data.writer_cells.date_joins {
        ids.insert(join.mm_html_id.clone());
        ids.extend(join.dd_html_id.iter().cloned());
        ids.insert(join.yyyy_html_id.clone());
    }
    for join in &data.writer_cells.xbox_joins {
        ids.extend(join.html_ids.iter().cloned());
    }
    for join in &data.writer_cells.derived_joins {
        ids.insert(join.html_id.clone());
    }
    ids
}

fn nearly(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn self_boxed(cell: &CellData, rules: &[bir_sheet::RectRule]) -> bool {
    let exact_fill = rules.iter().any(|rule| {
        !black(&rule.fill)
            && !rule.fill.is_empty()
            && nearly(rule.x, cell.x, 0.05)
            && nearly(rule.y, cell.y, 0.05)
            && nearly(rule.w, cell.w, 0.05)
            && nearly(rule.h, cell.h, 0.05)
    });
    let edge = rules.iter().any(|rule| {
        rule.fill == "#000"
            && nearly(rule.x, cell.x, 0.8)
            && nearly(rule.y, cell.y, 0.8)
            && (nearly(rule.w, cell.w, 0.8) || nearly(rule.h, cell.h, 0.8))
    });
    exact_fill && edge
}

fn same_rect(rule: &bir_sheet::RectRule, rect: Rect) -> bool {
    nearly(rule.x, rect.x, 0.05)
        && nearly(rule.y, rect.y, 0.05)
        && nearly(rule.w, rect.w, 0.05)
        && nearly(rule.h, rect.h, 0.05)
}

fn page(data: &SheetData, paper: usize, page: usize, joined: &BTreeSet<String>) -> Page {
    let page = &data.papers[paper].pages[page];
    let rect_rules: Vec<_> = page
        .rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) => Some(rect.clone()),
            _ => None,
        })
        .collect();
    let self_rects: Vec<Rect> = page
        .cells
        .iter()
        .filter(|cell| self_boxed(cell, &rect_rules))
        .map(|cell| Rect {
            x: cell.x,
            y: cell.y,
            w: cell.w,
            h: cell.h,
        })
        .collect();
    let mut across = Vec::new();
    let mut down = Vec::new();
    for rule in &rect_rules {
        let (x, y, w, h) = (rule.x, rule.y, rule.w, rule.h);
        // Shorthand #000 rules are the converter's rendering of a cell's own
        // CSS box-shadow or slot tick. They were never SVG drawing rules in
        // the HTML oracle; a self-boxed cell vouches for its own sides instead.
        if rule.fill == "#000" {
            continue;
        }
        if self_rects.iter().any(|rect| same_rect(rule, *rect)) {
            continue;
        }
        if black(&rule.fill) {
            if w >= h {
                across.push(Edge {
                    at: y + h / 2.0,
                    half: h / 2.0,
                    from: x,
                    to: x + w,
                });
            } else {
                down.push(Edge {
                    at: x + w / 2.0,
                    half: w / 2.0,
                    from: y,
                    to: y + h,
                });
            }
        } else {
            for at in [y, y + h] {
                across.push(Edge {
                    at,
                    half: 0.0,
                    from: x,
                    to: x + w,
                });
            }
            for at in [x, x + w] {
                down.push(Edge {
                    at,
                    half: 0.0,
                    from: y,
                    to: y + h,
                });
            }
        }
    }

    let mut cells = Vec::new();
    let mut tiles = Vec::new();
    for cell in &page.cells {
        let boxed = self_boxed(cell, &rect_rules);
        if boxed {
            tiles.push(Tile {
                id: cell.id.clone(),
                rect: Rect {
                    x: cell.x,
                    y: cell.y,
                    w: cell.w,
                    h: cell.h,
                },
            });
        }
        let has_input =
            !cell.inputs.is_empty() || cell.comb_slots.iter().any(|slot| slot.input.is_some());
        let stamped = cell
            .inputs
            .iter()
            .chain(
                cell.comb_slots
                    .iter()
                    .filter_map(|slot| slot.input.as_ref()),
            )
            .any(|input| input.name != cell.id);
        let printed = if joined.contains(&cell.id) {
            has_input
        } else {
            stamped
        };
        if !printed {
            continue;
        }
        cells.push(Cell {
            id: cell.id.clone(),
            comb: cell.comb.is_some(),
            rect: Rect {
                x: cell.x,
                y: cell.y,
                w: cell.w,
                h: cell.h,
            },
            slot_lefts: cell.comb_slots.iter().map(|slot| slot.x).collect(),
            self_boxed: boxed,
            own_ticks: rect_rules
                .iter()
                .filter(|rule| {
                    rule.fill == "#000"
                        && rule.w < rule.h
                        && rule.h < cell.h * 0.6
                        && rule.x >= cell.x - 0.1
                        && rule.x + rule.w <= cell.x + cell.w + 0.1
                        && rule.y >= cell.y - 0.1
                        && rule.y + rule.h <= cell.y + cell.h + 0.1
                })
                .map(|rule| rule.x + rule.w)
                .collect(),
        });
    }
    (across, down, cells, tiles)
}

fn overlap(a0: f64, a1: f64, b0: f64, b1: f64) -> f64 {
    (a1.min(b1) - a0.max(b0)).max(0.0)
}

fn row_spans(cell: &Cell, tiles: &[Tile], e: &Edge) -> bool {
    let Rect { y, h, .. } = cell.rect;
    let mut row: Vec<Rect> = tiles
        .iter()
        .filter(|tile| tile.id != cell.id)
        .map(|tile| tile.rect)
        .chain(std::iter::once(cell.rect))
        .filter(|r| {
            (r.y - y).abs() <= TOL
                && (r.y + r.h - (y + h)).abs() <= TOL
                && e.from - TOL <= r.x
                && r.x + r.w <= e.to + TOL
        })
        .collect();
    row.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut end = e.from;
    for r in &row {
        if (r.x - end).abs() > TOL {
            return false;
        }
        end = r.x + r.w;
    }
    (e.to - end).abs() <= TOL
}

fn misplacement(cell: &Cell, across: &[Edge], down: &[Edge], tiles: &[Tile]) -> Option<String> {
    let Rect { x, y, w, h } = cell.rect;
    let (x1, y1) = (x + w, y + h);
    let on_across = |at: f64| {
        across.iter().any(|e| {
            (e.at - at).abs() <= TOL + e.half
                && if cell.self_boxed {
                    row_spans(cell, tiles, e)
                } else {
                    overlap(x, x1, e.from, e.to) >= 0.5 * w
                }
        })
    };
    let on_down = |at: f64| {
        cell.self_boxed
            || down.iter().any(|e| {
                (e.at - at).abs() <= TOL + e.half && overlap(y, y1, e.from, e.to) >= 0.5 * h
            })
    };
    let mut wrong: Vec<&str> = [
        ("top", on_across(y)),
        ("bottom", on_across(y1)),
        ("left", on_down(x)),
        ("right", on_down(x1)),
    ]
    .into_iter()
    .filter(|(_, ok)| !ok)
    .map(|(side, _)| side)
    .collect();
    if cell.comb && cell.slot_lefts.len() > 1 {
        let bounds = &cell.slot_lefts[1..];
        let hit = bounds
            .iter()
            .filter(|&&b| {
                cell.own_ticks.iter().any(|&t| (t - b).abs() <= 1.6)
                    || down.iter().any(|e| {
                        (e.at - b).abs() <= 1.6 + e.half
                            && overlap(y - 2.0, y1 + 2.0, e.from, e.to) > 0.0
                    })
            })
            .count();
        if (hit as f64) < TICKS * bounds.len() as f64 {
            wrong.push("slots");
        }
    }
    (!wrong.is_empty()).then(|| {
        format!(
            "{} at ({x:.2}, {y:.2}) {w:.2}x{h:.2}: {} off the drawing",
            cell.id,
            wrong.join(", ")
        )
    })
}

fn misplaced(slug: &str) -> Vec<(String, String)> {
    let data = sheet_data(slug);
    let joined = joined_cell_ids(&data);
    let mut out = Vec::new();
    for paper in 0..data.papers.len() {
        for page_index in 0..data.papers[paper].pages.len() {
            let (across, down, cells, tiles) = page(&data, paper, page_index, &joined);
            for cell in &cells {
                if let Some(why) = misplacement(cell, &across, &down, &tiles) {
                    out.push((cell.id.clone(), why));
                }
            }
        }
    }
    out
}

#[test]
fn every_value_cell_lies_on_its_drawn_box() {
    let known: BTreeSet<(&str, &str)> = KNOWN.iter().copied().collect();
    let mut new = Vec::new();
    let mut found = BTreeSet::new();
    let slugs = bir_sheet::embedded_slugs();
    assert_eq!(slugs.len(), 44, "{slugs:?}");
    for slug in &slugs {
        for (id, why) in misplaced(slug) {
            if let Some(entry) = known.iter().find(|(s, c)| s == slug && *c == id) {
                found.insert(*entry);
            } else {
                new.push(format!("{slug} {why}"));
            }
        }
    }
    let fixed: Vec<_> = known.difference(&found).collect();
    assert!(
        new.is_empty(),
        "value cells off their drawn boxes ({}):\n{}",
        new.len(),
        new.join("\n")
    );
    assert!(
        fixed.is_empty(),
        "now on their boxes, drop them from KNOWN: {fixed:?}"
    );
}

fn first_page(slug: &str) -> Page {
    let data = sheet_data(slug);
    let joined = joined_cell_ids(&data);
    page(&data, 0, 0, &joined)
}

#[test]
fn a_cell_a_few_points_off_its_box_fails() {
    let (across, down, cells, tiles) = first_page("2200t-2020");
    let mut yes = cells.into_iter().find(|c| c.id == "p1c1030").unwrap();
    assert_eq!(misplacement(&yes, &across, &down, &tiles), None);
    yes.rect.x += 3.12;
    yes.rect.y += 11.7;
    assert!(misplacement(&yes, &across, &down, &tiles).is_some());
}

#[test]
fn a_self_boxed_cell_off_the_printed_row_fails() {
    let (across, down, cells, tiles) = first_page("0605-1999");
    let mut tin = cells.into_iter().find(|c| c.id == "p1c25").unwrap();
    assert!(tin.self_boxed);
    assert_eq!(misplacement(&tin, &across, &down, &tiles), None);
    tin.rect.y += 4.0;
    assert!(misplacement(&tin, &across, &down, &tiles).is_some());
}

#[test]
fn a_self_boxed_cell_shrunk_inside_its_row_fails() {
    let (across, down, cells, tiles) = first_page("0605-1999");
    let mut tin = cells.into_iter().find(|c| c.id == "p1c25").unwrap();
    assert!(tin.self_boxed);
    assert_eq!(misplacement(&tin, &across, &down, &tiles), None);
    tin.rect.w /= 2.0;
    let why = misplacement(&tin, &across, &down, &tiles).unwrap();
    assert!(why.contains("top, bottom"), "{why}");
}
