//! The draft, the paper and the filed upload hold the same TINs: the nine
//! digits and the branch of the taxpayer, the spouse and every other party.

use super::*;

const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/v2-print-input");

/// One party's TIN as the draft holds it: nine digits and a branch (of five
/// digits or three, or none) that no other party of the draft has.
#[derive(Clone)]
struct Tin {
    path: String,
    root: String,
    branch: String,
}

impl Tin {
    /// Whether `digits`, printed or filed behind the nine, are the branch: as
    /// the draft writes it or over five boxes.
    fn has_branch(&self, digits: &str) -> bool {
        digits.starts_with(&self.branch) || digits.starts_with(&format!("{:0>5}", self.branch))
    }

    /// Whether the upload files the TIN: whole in one field, or its last
    /// three digits and its branch in fields of their own.
    fn is_filed_in(&self, upload: &BTreeMap<String, String>) -> bool {
        let whole = |value: &String| {
            let digits: String = value.chars().filter(char::is_ascii_digit).collect();
            digits.len() == value.len() - value.matches('-').count()
                && digits
                    .strip_prefix(&self.root)
                    .is_some_and(|branch| branch.len() <= 5 && self.has_branch(branch))
        };
        upload.values().any(whole)
            || (upload.values().any(|value| *value == self.root[6..])
                && upload
                    .values()
                    .any(|value| value.len() <= 5 && self.has_branch(value)))
    }
}

fn party_tin(path: &str, index: usize) -> Tin {
    let root = if path == "/tin" {
        "246813579".to_string()
    } else {
        format!("{}{}{}", 311 + index, 422 + index, 533 + index)
    };
    Tin {
        path: path.to_string(),
        root,
        branch: format!("{:05}", if path == "/tin" { 12 } else { 23 + index }),
    }
}

/// Gives every TIN of `draft` its own digits and branch.
fn give_every_party_a_tin(draft: &mut Value) -> Vec<Tin> {
    fn texts(value: &Value, path: &str, out: &mut Vec<(String, String)>) {
        match value {
            Value::Object(map) => {
                for (key, value) in map {
                    texts(value, &format!("{path}/{}", key.replace('/', "~1")), out);
                }
            }
            Value::Array(list) => {
                for (index, value) in list.iter().enumerate() {
                    texts(value, &format!("{path}/{index}"), out);
                }
            }
            Value::String(text) => out.push((path.to_string(), text.clone())),
            _ => {}
        }
    }
    let mut all = Vec::new();
    texts(draft, "", &mut all);
    let mut tins = Vec::new();
    for (path, text) in &all {
        // 1701 files an employer's row once it says whose employer it is; the
        // joint sample leaves that open for its spouse's employer.
        if let Some(row) = path.strip_suffix("/employer_tin") {
            let owner = format!("{row}/owner");
            if !text.is_empty() && draft.pointer(&owner) == Some(&Value::Null) {
                set_draft_path(draft, &owner, json!("Spouse"));
            }
        }
        let name = path.rsplit('/').next().unwrap_or_default();
        let digits = text.chars().filter(char::is_ascii_digit).count();
        if !(name == "tin" || name.ends_with("_tin")) || digits < 9 {
            continue;
        }
        let mut tin = party_tin(path, tins.len());
        let branch_path = path.replace("_tin", "_branch_code");
        let whole = if draft.pointer(&branch_path).is_some() && branch_path != *path {
            set_draft_path(draft, &branch_path, json!(tin.branch));
            tin.root.clone()
        } else if path.contains("payee_signatory") || path.contains("payor_signatory") {
            tin.branch.clear();
            tin.root.clone()
        } else if digits == 12 {
            tin.branch.drain(..2);
            format!("{}{}", tin.root, tin.branch)
        } else {
            format!("{}{}", tin.root, tin.branch)
        };
        set_draft_path(draft, path, json!(whole));
        tins.push(tin);
    }
    if draft.get("payee_tin1").is_some() {
        let tin = party_tin("/payee_tin", tins.len());
        for (path, part) in [
            ("/payee_tin1", &tin.root[..3]),
            ("/payee_tin2", &tin.root[3..6]),
            ("/payee_tin3", &tin.root[6..]),
            ("/payee_tin_branch", &tin.branch),
        ] {
            set_draft_path(draft, path, json!(part));
        }
        tins.push(tin);
    }
    // The page's own copies of the taxpayer's TIN.
    let Some(own) = tins.iter().find(|tin| tin.path == "/tin").cloned() else {
        return tins;
    };
    for (path, _) in &all {
        if !(path.starts_with("/preserved_transport_fields/")
            || path.starts_with("/raw_editor_state/singleton_fields/"))
        {
            continue;
        }
        let name = path.trim_end_matches("/text").rsplit(':').next().unwrap();
        let part = if name.contains("Signatory") || name.ends_with("/state") {
            continue;
        } else if name.ends_with("TIN1") {
            &own.root[..3]
        } else if name.ends_with("TIN2") {
            &own.root[3..6]
        } else if name.ends_with("TIN3") {
            &own.root[6..]
        } else if name.ends_with("TIN4") || name.contains("ranch") {
            &own.branch
        } else {
            continue;
        };
        set_draft_path(draft, path, json!(part));
    }
    tins
}

/// The digits each row of boxes prints, left to right, page by page.
fn printed_rows(filled: &bir_sheet::FilledSheet) -> Vec<(usize, String, String)> {
    let mut rows = Vec::new();
    let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
    for (page, filled_page) in pages.enumerate() {
        let middle = |cell: &bir_sheet::FilledCell| cell.cell.y + cell.cell.h / 2.0;
        let mut cells: Vec<_> = filled_page.cells.iter().collect();
        cells.sort_by(|a, b| {
            middle(a)
                .total_cmp(&middle(b))
                .then(a.cell.x.total_cmp(&b.cell.x))
        });
        for lead in &cells {
            let mut row: Vec<_> = cells
                .iter()
                .filter(|cell| {
                    (middle(cell) - middle(lead)).abs() <= 3.0 && cell.cell.x >= lead.cell.x
                })
                .collect();
            row.sort_by(|a, b| a.cell.x.total_cmp(&b.cell.x));
            let digits: String = row
                .iter()
                .flat_map(|cell| &cell.runs)
                .flat_map(|run| run.text.text.chars())
                .filter(char::is_ascii_digit)
                .collect();
            rows.push((page + 1, lead.cell.id.clone(), digits));
        }
    }
    rows
}

#[test]
fn every_tin_is_the_same_in_the_draft_on_paper_and_in_the_upload() {
    setup();
    let mut wrong = Vec::new();
    let mut seen = BTreeSet::new();
    let mut files: Vec<_> = std::fs::read_dir(SAMPLES)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    for file in files {
        let input: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let (stem, code, slug) = (
            input["stem"].as_str().unwrap(),
            input["form_code"].as_str().unwrap(),
            input["slug"].as_str().unwrap(),
        );
        if !input["draft"].is_object() {
            continue;
        }
        let kind = kind_of(code).unwrap();
        let mut draft = input["draft"].clone();
        let tins = give_every_party_a_tin(&mut draft);
        assert!(!tins.is_empty(), "{stem}: no TIN in the draft");
        seen.insert(code.to_string());
        let upload = agent::field_map(kind, &draft).unwrap_or_else(|e| panic!("{stem}: {e}"));
        let (fields, _, _) = with_database(|db| print_map(db, kind, &draft)).unwrap();
        let sheet = bir_sheet::embedded_sheet(slug).unwrap();
        let filled = bir_sheet::fill_sheet(&sheet, &fields).unwrap();
        let rows = printed_rows(&filled);
        for tin in &tins {
            let printed: Vec<_> = rows
                .iter()
                .filter(|(_, _, digits)| digits.starts_with(&tin.root))
                .collect();
            if printed.is_empty() {
                wrong.push(format!("{stem} {}: on no page", tin.path));
            }
            if !tin.is_filed_in(&upload) {
                wrong.push(format!("{stem} {}: not in the upload", tin.path));
            }
            for (page, id, digits) in printed {
                if !tin.has_branch(&digits[9..]) {
                    wrong.push(format!("{stem} {} page {page} {id}: {digits}", tin.path));
                }
            }
        }
        // No page header is left without a party's TIN.
        let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
        for (page, id) in pages.enumerate().flat_map(|(page, filled)| {
            filled
                .cells
                .iter()
                .filter(|cell| cell.cell.writer_key.contains("tin_digits"))
                .map(move |cell| (page + 1, &cell.cell.id))
        }) {
            let holds_a_tin = rows.iter().any(|(at, lead, digits)| {
                *at == page && lead == id && tins.iter().any(|tin| digits.starts_with(&tin.root))
            });
            if !holds_a_tin {
                wrong.push(format!("{stem} page {page} {id}: no TIN"));
            }
        }
        for (key, value) in &upload {
            let name = key.to_ascii_lowercase();
            if (name.contains("branch") || name.contains("tin4") || name.contains("tinc4"))
                && !value.is_empty()
                && !tins
                    .iter()
                    .any(|tin| !tin.branch.is_empty() && tin.has_branch(value))
            {
                wrong.push(format!("{stem} upload {key} = {value}"));
            }
        }
    }
    assert_eq!(seen.len(), 44, "{seen:?}");
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
