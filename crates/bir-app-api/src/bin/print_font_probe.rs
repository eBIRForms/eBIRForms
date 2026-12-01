use std::path::Path;

fn minimum<'a>(
    rows: impl Iterator<Item = &'a bir_app_api::print_fonts::PrintedFont>,
) -> Option<&'a bir_app_api::print_fonts::PrintedFont> {
    rows.min_by(|a, b| {
        a.effective_pt
            .partial_cmp(&b.effective_pt)
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let rows = bir_app_api::print_fonts::probe_all(&root).expect("print font probe");
    let below: Vec<_> = rows
        .iter()
        .filter(|row| {
            !row.figure && bir_app_api::print_fonts::below_floor_hundredths(row.effective_pt)
        })
        .collect();
    println!("{}", serde_json::to_string_pretty(&rows).unwrap());
    for slug in bir_app_api::print_fonts::FLOOR_SLUGS {
        let own: Vec<_> = rows.iter().filter(|row| row.slug == *slug).collect();
        let non_figure = minimum(own.iter().copied().filter(|row| !row.figure));
        let figure = minimum(own.iter().copied().filter(|row| row.figure));
        eprintln!(
            "{slug}: non-figure {:.2}pt at {} [{}]; figure {:.2}pt at {} [{}]",
            non_figure.map(|r| r.effective_pt).unwrap_or(f64::NAN),
            non_figure.map(|r| r.id.as_str()).unwrap_or("-"),
            non_figure.map(|r| r.key.as_str()).unwrap_or("-"),
            figure.map(|r| r.effective_pt).unwrap_or(f64::NAN),
            figure.map(|r| r.id.as_str()).unwrap_or("-"),
            figure.map(|r| r.key.as_str()).unwrap_or("-"),
        );
    }
    if !below.is_empty() {
        eprintln!(
            "{} non-figure filled values print below 7.5pt effective",
            below.len()
        );
        std::process::exit(1);
    }
}
