//! A continued row on a continuation strip prints its row number and its
//! values; the template row's other marks (decimal dots, % signs, slashes)
//! are not repeated.

#[test]
fn a_continued_row_repeats_only_its_row_number() {
    let mut rows = 0usize;
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = bir_sheet::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = bir_sheet::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
        for strip in filled.papers.iter().flat_map(|paper| &paper.strips) {
            for caption in &strip.captions {
                let Some((_, row)) = caption.id.rsplit_once("-r") else {
                    continue;
                };
                if row.is_empty() || !row.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                rows += 1;
                let text = caption.text.trim();
                let row_label = text.bytes().all(|b| b.is_ascii_digit())
                    || (text.len() == 1 && text.as_bytes()[0].is_ascii_uppercase());
                assert!(
                    row_label,
                    "{} {} {}: a continued row repeats {text:?}",
                    sample.sample, strip.id, caption.id
                );
            }
        }
    }
    assert!(rows > 0, "the samples continue some numbered rows");
    println!("checked {rows} continued-row captions");
}
