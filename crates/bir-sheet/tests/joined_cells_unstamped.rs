//! No input inside a joined cell carries a writer-key name other than its
//! cell id. The committed-sheet fill joins through the cell target and also
//! fills direct writer-key inputs; a stamped joined input would be written
//! twice.

mod support;

use std::collections::BTreeSet;

use support::sheet_data;

fn joined_cell_ids(data: &bir_sheet::SheetData) -> BTreeSet<String> {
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

fn stamped_joined_inputs(data: &bir_sheet::SheetData) -> Vec<String> {
    let joined = joined_cell_ids(data);
    let mut stamped = Vec::new();
    for paper in &data.papers {
        for page in &paper.pages {
            for cell in &page.cells {
                if !joined.contains(&cell.id) {
                    continue;
                }
                for input in cell.inputs.iter().chain(
                    cell.comb_slots
                        .iter()
                        .filter_map(|slot| slot.input.as_ref()),
                ) {
                    if input.name != cell.id {
                        stamped.push(format!("{}: input named {:?}", cell.id, input.name));
                    }
                }
            }
        }
    }
    stamped
}

#[test]
fn no_input_of_a_joined_cell_is_named_other_than_its_cell() {
    let slugs = bir_sheet::embedded_slugs();
    assert_eq!(slugs.len(), 44, "{slugs:?}");
    let (mut cells, mut inputs, mut stamped) = (0, 0, Vec::new());
    for slug in slugs {
        let data = sheet_data(slug);
        let joined = joined_cell_ids(&data);
        for paper in &data.papers {
            for page in &paper.pages {
                for cell in &page.cells {
                    if !joined.contains(&cell.id) {
                        continue;
                    }
                    cells += 1;
                    inputs += cell.inputs.len()
                        + cell
                            .comb_slots
                            .iter()
                            .filter(|slot| slot.input.is_some())
                            .count();
                }
            }
        }
        stamped.extend(
            stamped_joined_inputs(&data)
                .into_iter()
                .map(|p| format!("{slug} {p}")),
        );
    }
    eprintln!("joined cells checked: {cells}, their inputs: {inputs}");
    assert!(cells > 0 && inputs > 0, "no joined cell found to check");
    assert!(
        stamped.is_empty(),
        "inputs of joined cells carry another name than their cell \
         (the fill would write them twice) ({}):\n{}",
        stamped.len(),
        stamped.join("\n")
    );
}

#[test]
fn a_stamped_input_in_a_sheet_joins_cell_fails() {
    let mut data = sheet_data("2550m-2007");
    assert!(joined_cell_ids(&data).contains("p1c127"));
    assert_eq!(stamped_joined_inputs(&data), Vec::<String>::new());
    let mut changed = false;
    for paper in &mut data.papers {
        for page in &mut paper.pages {
            for cell in &mut page.cells {
                if cell.id != "p1c127" {
                    continue;
                }
                for slot in &mut cell.comb_slots {
                    if slot.index == 0
                        && let Some(input) = &mut slot.input
                    {
                        input.name = "frm2550m:txtTIN1".to_string();
                        changed = true;
                    }
                }
            }
        }
    }
    assert!(changed, "p1c127 slot input exists");
    assert_eq!(
        stamped_joined_inputs(&data),
        vec!["p1c127: input named \"frm2550m:txtTIN1\"".to_string()]
    );
}
