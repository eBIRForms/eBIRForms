use bir_sheet::{FlowStripKind, embedded_sheet, fill_sheet, layout};

#[test]
fn fill_sheet_adds_continuation_flow_strips_for_overflowing_rows() {
    let sample = bir_sheet_test_fixtures::print_map_samples()
        .into_iter()
        .find(|sample| sample.slug == "1801-2018" && sample.sample == "1801-09162025")
        .expect("1801 overflow sample");
    let sheet = embedded_sheet(sample.slug).expect("embedded sheet");
    let official_pages: usize = sheet.papers.iter().map(|paper| paper.pages.len()).sum();
    let filled = fill_sheet(&sheet, &sample.fields).expect("fill");
    let strips: Vec<_> = filled
        .papers
        .iter()
        .flat_map(|paper| paper.strips.iter())
        .filter(|strip| {
            matches!(
                strip.kind,
                FlowStripKind::Continuation | FlowStripKind::Band
            )
        })
        .collect();
    assert!(
        !strips.is_empty(),
        "overflowing schedule rows must produce continuation or band strips"
    );
    assert!(
        strips.iter().any(|strip| !strip.cells.is_empty()),
        "continuation strips must carry filled row cells"
    );
    let output_pages = layout(&filled).expect("layout").len();
    assert!(
        output_pages > official_pages,
        "continuation strips must become output pages: official {official_pages}, output {output_pages}"
    );
}
