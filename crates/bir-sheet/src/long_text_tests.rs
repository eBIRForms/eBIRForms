//! A long text in every text box of every form: whole, once, legible, and
//! never on a sheet of its own.

use std::collections::{BTreeMap, BTreeSet};

use crate::{FilledCell, SheetData};

/// The text fields of each form that take ten letters or more, by the key
/// their box prints, with the most letters the field takes (0: no limit).
type TextFields = BTreeMap<String, BTreeMap<String, usize>>;

fn text_fields() -> TextFields {
    serde_json::from_str(include_str!("../tests/fixtures/text-fields.json")).expect("text fields")
}

/// Words of `letters` letters and spaces that no other field holds.
fn long_text(number: usize, letters: usize) -> String {
    const WORDS: &str = "MANUFACTURING AND WHOLESALE TRADING OF GENERAL MERCHANDISE INCLUDING \
                         MANAGEMENT SERVICES RENDERED FOR COMMERCIAL BUILDINGS ";
    let mut text: String = format!("T{number:03} ")
        .chars()
        .chain(WORDS.chars().cycle())
        .take(letters)
        .collect();
    if text.ends_with(' ') {
        text.pop();
        text.push('S');
    }
    text
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn printed(cell: &FilledCell) -> String {
    let mut runs: Vec<_> = cell.runs.iter().collect();
    runs.sort_by_key(|run| run.slot_index);
    runs.iter().map(|run| compact(&run.text.text)).collect()
}

/// The own boxes of each of `fields`: those of its joins, else those that
/// name it.
fn boxes_of<'a>(data: &'a SheetData, key: &str) -> Vec<&'a str> {
    let joined = data
        .writer_cells
        .joins
        .iter()
        .find(|join| join.writer_key == key);
    match joined {
        Some(join) => join.html_ids.iter().map(String::as_str).collect(),
        None => data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
            .filter(|cell| cell.writer_key == key)
            .map(|cell| cell.id.as_str())
            .collect(),
    }
}

#[test]
fn every_long_text_prints_whole_and_once_in_its_own_box() {
    const NO_LIMIT_LETTERS: usize = 120;
    const LONGEST_NAME_LETTERS: usize = 300;
    let text_fields = text_fields();
    let (mut faults, mut texts, mut forms) = (Vec::new(), 0, 0);
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        forms += 1;
        let limits = &text_fields[slug];
        let headers = crate::fill::later_header_cells(&data);
        let groups = crate::fill::line_group_cells(&data);
        // The lines after a text's first hold what the first leaves.
        let later: BTreeSet<&str> = groups
            .iter()
            .flat_map(|group| group.iter().skip(1).map(|line| line.1.as_str()))
            .collect();
        let fields: BTreeMap<String, String> = limits
            .iter()
            .filter(|(key, _)| !later.contains(key.as_str()))
            .enumerate()
            .map(|(number, (key, limit))| {
                // The tax profile takes a name or an address of any length.
                let low = key.to_ascii_lowercase();
                let letters = match *limit {
                    0 if low.contains("name") || low.contains("addr") => LONGEST_NAME_LETTERS,
                    0 => NO_LIMIT_LETTERS,
                    limit => limit,
                };
                (key.clone(), long_text(number + 1, letters))
            })
            .collect();
        let (_, output) = match crate::fill::lay_out(&data, &fields) {
            Ok(laid_out) => laid_out,
            Err(crate::SheetDataError::Validation(why)) => {
                faults.push(format!("{slug}: no layout: {why}"));
                continue;
            }
            Err(error) => panic!("{slug}: {error}"),
        };
        if !output.taller.is_empty() {
            faults.push(format!(
                "{slug}: rows still ask for height: {:?}",
                output.taller
            ));
        }
        let filled = crate::fill_sheet(&data, &fields).expect("filled sheet");
        let extra = filled.papers.iter().flat_map(|paper| &paper.strips).count();
        if extra > 0 {
            faults.push(format!("{slug}: {extra} strips on an additional sheet"));
        }
        let cells: Vec<&FilledCell> = filled
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
            .collect();
        let floor = crate::fill::text_floor(&data);
        for (key, value) in &fields {
            texts += 1;
            let want = compact(value);
            // The boxes the text goes over: its lines, or its own box.
            let own: Vec<Vec<&str>> = groups
                .iter()
                .find(|group| group.first().is_some_and(|line| line.1 == *key))
                .map_or_else(
                    || {
                        boxes_of(&data, key)
                            .into_iter()
                            .map(|id| vec![id])
                            .collect()
                    },
                    |group| vec![group.iter().map(|line| line.0.as_str()).collect()],
                );
            if own.iter().all(Vec::is_empty) {
                faults.push(format!("{slug} {key}: no box"));
            }
            for ids in own {
                let mine: Vec<&FilledCell> = ids
                    .iter()
                    .filter_map(|id| cells.iter().find(|cell| cell.cell.id == *id).copied())
                    .collect();
                let got: String = mine.iter().map(|cell| printed(cell)).collect();
                let repeated = ids.iter().all(|id| headers.contains(id));
                if !got.eq_ignore_ascii_case(&want) && !(repeated && got.ends_with("...")) {
                    faults.push(format!("{slug} {ids:?} {key}: prints {got:?}"));
                }
                // A form set smaller than that prints at its own size.
                let own_size = mine
                    .iter()
                    .flat_map(|cell| &cell.cell.inputs)
                    .map(|input| input.style.size)
                    .fold(floor, f64::min);
                let least = mine
                    .iter()
                    .flat_map(|cell| &cell.runs)
                    .map(|run| run.text.size)
                    .fold(f64::INFINITY, f64::min);
                // A word that would not fit its box at that size may take less.
                let measure = |text: &str| crate::arimo_width_pt(text, own_size);
                let long_word = value.split(' ').map(measure).fold(0.0, f64::max);
                let narrowest = mine.iter().map(|cell| cell.cell.w).fold(f64::MAX, f64::min);
                let least_size = if long_word > narrowest - 10.0 {
                    crate::fill::word_floor(&data).min(own_size)
                } else {
                    own_size
                };
                if least < least_size - 0.05 {
                    faults.push(format!("{slug} {ids:?} {key}: at {least:.2} pt"));
                }
            }
        }
    }
    eprintln!("{texts} texts on {forms} forms");
    assert_eq!(forms, 44);
    assert!(texts > 600, "only {texts} texts");
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// A text longer than a page goes on in its column on the lettered pages
/// after it: every letter is on the paper, in order, each part within its box
/// and its page.
#[test]
fn a_text_longer_than_a_page_goes_on_in_its_column() {
    const LETTERS: usize = 9000;
    let text_fields = text_fields();
    let (mut faults, mut parted, mut forms) = (Vec::new(), 0, BTreeSet::new());
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let headers = crate::fill::later_header_cells(&data);
        let groups = crate::fill::line_group_cells(&data);
        // The narrowest boxes of the form that no other line follows.
        let mut boxes: Vec<(f64, &String, &str)> = text_fields[slug]
            .keys()
            .filter(|key| {
                !groups
                    .iter()
                    .any(|group| group.iter().any(|line| line.1 == **key))
            })
            .filter_map(|key| {
                let [id] = boxes_of(&data, key)[..] else {
                    return None;
                };
                let cell = data
                    .papers
                    .iter()
                    .flat_map(|paper| &paper.pages)
                    .flat_map(|page| &page.cells)
                    .find(|cell| cell.id == id)?;
                (!headers.contains(id)).then_some((cell.w, key, id))
            })
            .collect();
        boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, key, id) in boxes.into_iter().take(2) {
            let value = long_text(1, LETTERS);
            let fields = BTreeMap::from([(key.clone(), value.clone())]);
            let (_, output) = match crate::fill::lay_out(&data, &fields) {
                Ok(laid_out) => laid_out,
                Err(error) => {
                    faults.push(format!("{slug} {key}: {error}"));
                    continue;
                }
            };
            if !output.taller.is_empty() {
                faults.push(format!("{slug} {key}: asks for {:?}", output.taller));
            }
            let filled = crate::fill_sheet(&data, &fields).expect("filled sheet");
            let mut got = String::new();
            let mut parts = 0;
            for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
                let own = |cell: &&FilledCell| {
                    cell.cell.id == id || cell.cell.id.starts_with(&format!("{id}~"))
                };
                for cell in page.cells.iter().filter(own) {
                    parts += 1;
                    got += &printed(cell);
                    let bottom = cell.cell.y + cell.cell.h;
                    if bottom > page.height {
                        faults.push(format!("{slug} {key}: {} ends at {bottom}", cell.cell.id));
                    }
                    for run in &cell.runs {
                        let text = &run.text;
                        let lines = text.text.split('\n').count() as f64;
                        if lines * text.line_height > cell.cell.h + 0.05 {
                            faults.push(format!(
                                "{slug} {key}: {lines} lines in {} of {:.1} pt",
                                cell.cell.id, cell.cell.h
                            ));
                        }
                    }
                }
            }
            if !got.eq_ignore_ascii_case(&compact(&value)) {
                faults.push(format!(
                    "{slug} {key}: {} of {} letters in {parts} parts",
                    got.len(),
                    compact(&value).len()
                ));
            }
            if parts > 1 {
                parted += 1;
                forms.insert(slug);
            }
        }
    }
    eprintln!("{parted} texts over several pages on {} forms", forms.len());
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
    assert!(forms.len() >= 40, "only {} forms", forms.len());
}

/// The names of page 1 whose box is one short line: a company name longer
/// than the line prints whole, at a readable size.
#[test]
fn a_long_company_name_prints_whole_on_page_one() {
    const NAME: &str = "SAMPLE HOLDINGS AND DEVELOPMENT CORPORATION OF THE PHILIPPINES AND ITS \
                        AFFILIATED TRADING COMPANY INC.";
    for (slug, key, letters) in [
        ("1606-2018", "frm1606:txtBuyerName", 60),
        ("1606-2018", "frm1606:txtSellerName", 60),
        ("1706-2018", "frm1706:txtBuyerName", 60),
        ("1706-2018", "frm1706:txtSellerName", 60),
        ("1701ms-2024", "frm1701MS:txtTaxpayerNo8a", 100),
        ("1701ms-2024", "derived:sp_name", 100),
        ("2550m-2007", "frm2550m:txtTaxPayerName", 100),
    ] {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let name: String = NAME.chars().take(letters).collect();
        assert_eq!(name.len(), letters, "{slug} {key}");
        let fields = BTreeMap::from([(key.to_string(), name.clone())]);
        let filled = crate::fill_sheet(&data, &fields).expect("fill");
        let ids = boxes_of(&data, key);
        let boxes: Vec<&FilledCell> = filled.papers[0].pages[0]
            .cells
            .iter()
            .filter(|cell| ids.contains(&cell.cell.id.as_str()))
            .collect();
        let print: String = boxes.iter().copied().map(printed).collect();
        assert_eq!(print, compact(&name), "{slug} {key} in {ids:?}");
        for run in boxes.iter().flat_map(|cell| &cell.runs) {
            assert!(
                run.text.size >= crate::fill::text_floor(&data) - 0.05,
                "{slug} {key} at {:.2} pt",
                run.text.size
            );
        }
    }
}

/// Every sample of every form, once as filed and once with a long text in
/// every text box: each text keeps its clear space from the lines on both
/// sides of its box, and nothing prints nearer than 24 pt to the foot of the
/// paper, but where BIR's own page does.
#[test]
fn texts_keep_clear_of_their_side_lines_and_pages_of_the_papers_foot() {
    let text_fields = text_fields();
    let mut cases: Vec<(String, &'static str, BTreeMap<String, String>)> =
        bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .map(|sample| (sample.sample.clone(), sample.slug, sample.fields))
            .collect();
    for slug in crate::embedded_slugs() {
        let fields = text_fields[slug]
            .iter()
            .enumerate()
            .map(|(number, (key, limit))| {
                let letters = if *limit == 0 { 120 } else { *limit };
                (key.clone(), long_text(number, letters))
            })
            .collect();
        cases.push((format!("{slug} long"), slug, fields));
    }
    let (mut faults, mut texts, mut pages) = (Vec::new(), 0, 0);
    for (name, slug, fields) in cases {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let foot = |height: f64, page: &crate::FormPageData| {
            height - crate::grow::content_bottom(page) * page.transform[3] - page.transform[5]
        };
        let own = data
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter().map(move |page| (paper.height, page)))
            .map(|(height, page)| foot(height, page))
            .fold(crate::grow::PAPER_FOOT_PT, f64::min);
        let filled = crate::fill_sheet(&data, &fields).expect("fill");
        for (index, (height, page)) in filled
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter().map(move |page| (paper.height, page)))
            .enumerate()
        {
            pages += 1;
            let as_data = crate::FormPageData {
                width: page.width,
                height: page.height,
                transform: page.transform,
                rules: page.rules.clone(),
                captions: page.captions.clone(),
                cells: page.cells.iter().map(|cell| cell.cell.clone()).collect(),
                bands: Vec::new(),
                rule6_layout: None,
            };
            let under = foot(height, &as_data);
            if under < own - 0.05 {
                faults.push(format!("{name} p{}: {under:.2} pt of foot", index + 1));
            }
            for cell in &page.cells {
                let [run] = cell.runs.as_slice() else {
                    continue;
                };
                let text = &run.text;
                if run.slot_index.is_some()
                    || !cell.cell.comb_slots.is_empty()
                    || cell.cell.inputs.len() != 1
                    || text.align != crate::TextAlign::Left
                    || text.text.trim().is_empty()
                {
                    continue;
                }
                texts += 1;
                let measure = crate::metrics::TextMeasure {
                    face: crate::metrics::Face::of_name(&text.face),
                    word_spacing_pt: text.word_spacing,
                    letter_spacing_pt: text.letter_spacing,
                };
                let widest = text
                    .text
                    .lines()
                    .map(|line| measure.width(line, text.size))
                    .fold(0.0, f64::max);
                let left = text.x - cell.cell.x;
                let right = cell.cell.x + cell.cell.w - text.x - widest;
                let least = crate::fill::side_space(cell.cell.w) - 0.1;
                if left < least || right < least {
                    faults.push(format!(
                        "{name} {}: {left:.2} and {right:.2} pt beside {:?} at {:.2} pt",
                        cell.cell.id, text.text, text.size
                    ));
                }
            }
        }
    }
    println!("{texts} texts on {pages} pages");
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults
            .iter()
            .take(80)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
