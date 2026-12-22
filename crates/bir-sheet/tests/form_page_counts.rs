//! The number of pages the app names for each form is the number its sheet
//! prints.

use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn every_form_names_the_pages_its_sheet_prints() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../forms/forms-schema.json");
    let forms: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut without_form: BTreeSet<&str> = bir_sheet::embedded_slugs().into_iter().collect();
    let mut wrong = Vec::new();
    for form in &forms {
        let (code, slug) = (form["c"].as_str().unwrap(), form["s"].as_str().unwrap());
        let Ok(sheet) = bir_sheet::embedded_sheet(slug) else {
            wrong.push(format!("{code}: no sheet is named {slug}"));
            continue;
        };
        without_form.remove(slug);
        let printed: usize = sheet.papers.iter().map(|paper| paper.pages.len()).sum();
        if form["pages"].as_u64() != Some(printed as u64) {
            wrong.push(format!(
                "{code}: named {}, its sheet prints {printed}",
                form["pages"]
            ));
        }
    }
    wrong.extend(without_form.iter().map(|slug| format!("{slug}: no form")));
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(forms.len(), 44, "forms compared");
}
