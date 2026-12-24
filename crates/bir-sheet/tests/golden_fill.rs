//! Golden print-fill captures from the HTML oracle.
//!
//! `BIR_SHEET_GOLDEN_UPDATE=1 cargo test -p bir-sheet --test golden_fill`
//! regenerates the committed JSON. Without that variable the test only checks
//! the captures. Empty untouched boxes are omitted; every non-empty printed
//! piece and every effective font size is retained. The same oracle documents
//! also pin the total output page count after continuation pagination.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct GoldenCell {
    text: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    font_size_pt: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    slots: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct GoldenSample {
    schema_version: u32,
    slug: String,
    sample: String,
    unprinted_keys: Vec<String>,
    cells: BTreeMap<String, GoldenCell>,
}

#[derive(Debug, Clone)]
struct InputPiece {
    order: usize,
    value: String,
    class: String,
    font_size_pt: Option<f64>,
    slot: Option<usize>,
    maxlength_one: bool,
}

#[derive(Debug, Default)]
struct CellPieces {
    base: Vec<InputPiece>,
    overflow: Vec<InputPiece>,
    decimal_peso: Vec<InputPiece>,
    decimal_cents: Vec<InputPiece>,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(" {name}=\"");
    let at = tag.find(&needle)? + needle.len();
    let end = tag[at..].find('"')?;
    Some(&tag[at..at + end])
}

fn unescape(text: &str) -> String {
    text.replace("&#10;", "\n")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn inline_font_size(tag: &str) -> Option<f64> {
    let style = attr(tag, "style")?;
    style.split(';').find_map(|part| {
        part.trim()
            .strip_prefix("font-size:")?
            .trim()
            .strip_suffix("pt")?
            .parse()
            .ok()
    })
}

fn rule_font_size(body: &str) -> Option<f64> {
    body.split(';').find_map(|part| {
        part.trim()
            .strip_prefix("font-size:")?
            .trim()
            .strip_suffix("pt")?
            .parse()
            .ok()
    })
}

fn selector_classes(selector: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for token in selector.split([',', ' ', '>']) {
        let mut rest = token;
        while let Some(at) = rest.find(".fh") {
            let start = at + 1;
            let len = rest[start..]
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
                .map(char::len_utf8)
                .sum::<usize>();
            if len > 0 {
                out.push(&rest[start..start + len]);
            }
            rest = &rest[start + len..];
        }
    }
    out
}

fn css_font_sizes(document: &str) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    let mut rest = document;
    while let Some(start) = rest.find("<style") {
        let after_open = &rest[start..];
        let Some(open_end) = after_open.find('>') else {
            break;
        };
        let css_start = start + open_end + 1;
        let Some(close) = rest[css_start..].find("</style>") else {
            break;
        };
        let css = &rest[css_start..css_start + close];
        for rule in css.split('}') {
            let Some((selector, body)) = rule.split_once('{') else {
                continue;
            };
            let Some(size) = rule_font_size(body) else {
                continue;
            };
            for class in selector_classes(selector) {
                out.entry(class.to_string()).or_insert(size);
            }
        }
        rest = &rest[css_start + close + "</style>".len()..];
    }
    out
}

fn effective_font_size(fonts: &BTreeMap<String, f64>, piece: &InputPiece) -> Option<f64> {
    piece.font_size_pt.or_else(|| {
        piece
            .class
            .split_whitespace()
            .filter(|class| class.starts_with("fh"))
            .find_map(|class| fonts.get(class).copied())
    })
}

fn suffix_slot(id: &str) -> Option<usize> {
    let (_, suffix) = id.rsplit_once("-s")?;
    suffix.parse().ok()
}

fn strip_scripts(document: &str) -> String {
    let mut out = String::with_capacity(document.len());
    let mut rest = document;
    while let Some(start) = rest.find("<script") {
        out.push_str(&rest[..start]);
        match rest[start..].find("</script>") {
            Some(end) => rest = &rest[start + end + "</script>".len()..],
            None => rest = "",
        }
    }
    out.push_str(rest);
    out
}

fn parse_pieces(document: &str) -> BTreeMap<String, CellPieces> {
    let without_scripts = strip_scripts(document);
    let document = without_scripts.as_str();
    let mut out: BTreeMap<String, CellPieces> = BTreeMap::new();
    #[derive(Clone)]
    struct Open {
        cell: Option<String>,
        continuation_page: Option<String>,
    }
    let mut open: Vec<Open> = Vec::new();
    let mut template_depth = 0usize;
    let mut rest = document;
    let mut order = 0usize;

    while let Some(at) = rest.find('<') {
        let after = &rest[at..];
        let Some(end_rel) = after.find('>') else {
            break;
        };
        let end = at + end_rel + 1;
        let tag = &rest[at..end];
        if tag.starts_with("<template") {
            template_depth += 1;
            rest = &rest[end..];
            continue;
        }
        if tag.starts_with("</template") {
            template_depth = template_depth.saturating_sub(1);
            rest = &rest[end..];
            continue;
        }
        if template_depth == 0 && tag.starts_with("<div") {
            let classes: Vec<&str> = attr(tag, "class")
                .unwrap_or_default()
                .split_whitespace()
                .collect();
            let cell = if classes.contains(&"c") {
                attr(tag, "id")
                    .or_else(|| attr(tag, "data-cell-id"))
                    .map(str::to_string)
            } else {
                None
            };
            let parent_page = open
                .iter()
                .rev()
                .find_map(|frame| frame.continuation_page.clone());
            let continuation_page = if classes.contains(&"page-continuation-band") {
                attr(tag, "id").map(str::to_string).or(parent_page)
            } else {
                parent_page
            };
            open.push(Open {
                cell,
                continuation_page,
            });
        } else if template_depth == 0 && tag.starts_with("</div") {
            open.pop();
        } else if template_depth == 0 && tag.starts_with("<input") {
            let class = attr(tag, "class").unwrap_or_default();
            if class.split_whitespace().any(|c| c == "fi") {
                let id = attr(tag, "id").unwrap_or_default();
                let nested_cell = open.iter().rev().find_map(|frame| frame.cell.clone());
                let overflow_cell = attr(tag, "data-overflow-of").map(str::to_string);
                let decimal_cell = attr(tag, "data-decimal-of").map(str::to_string);
                let cell = overflow_cell
                    .clone()
                    .or_else(|| decimal_cell.clone())
                    .or(nested_cell)
                    .unwrap_or_else(|| {
                        if let Some((base, _)) = id.rsplit_once("-s") {
                            base.to_string()
                        } else if let Some(base) = id.strip_suffix("-i") {
                            base.to_string()
                        } else if let Some((base, tail)) = id.rsplit_once("-i") {
                            if tail.bytes().all(|b| b.is_ascii_digit()) && !tail.is_empty() {
                                base.to_string()
                            } else {
                                id.to_string()
                            }
                        } else {
                            id.to_string()
                        }
                    });
                let continuation_page = open
                    .iter()
                    .rev()
                    .find_map(|frame| frame.continuation_page.clone());
                let cell = match continuation_page {
                    Some(page) if !cell.starts_with("cont_") => {
                        format!("{page}-band-header-{cell}")
                    }
                    _ => cell,
                };
                if !cell.is_empty() {
                    let piece = InputPiece {
                        order,
                        value: unescape(attr(tag, "value").unwrap_or_default()),
                        class: class.to_string(),
                        font_size_pt: inline_font_size(tag),
                        slot: attr(tag, "data-slot-index")
                            .and_then(|v| v.parse().ok())
                            .or_else(|| suffix_slot(id)),
                        maxlength_one: attr(tag, "maxlength") == Some("1"),
                    };
                    let entry = out.entry(cell).or_default();
                    if overflow_cell.is_some() {
                        entry.overflow.push(piece);
                    } else if attr(tag, "data-decimal-part") == Some("peso") {
                        entry.decimal_peso.push(piece);
                    } else if attr(tag, "data-decimal-part") == Some("cents") {
                        entry.decimal_cents.push(piece);
                    } else {
                        entry.base.push(piece);
                    }
                    order += 1;
                }
            }
        }
        rest = &rest[end.min(rest.len())..];
    }
    out
}

fn golden_cells(document: &str) -> BTreeMap<String, GoldenCell> {
    let fonts = css_font_sizes(document);
    parse_pieces(document)
        .into_iter()
        .filter_map(|(cell, pieces)| {
            let (mut display, decimal, overflow, split) = if !pieces.overflow.is_empty() {
                let split = pieces.overflow.len() > 1;
                (pieces.overflow, false, true, split)
            } else if !pieces.decimal_peso.is_empty() || !pieces.decimal_cents.is_empty() {
                let display = pieces
                    .decimal_peso
                    .into_iter()
                    .chain(pieces.decimal_cents)
                    .collect();
                (display, true, false, true)
            } else {
                let comb = pieces.base.iter().any(|piece| piece.slot.is_some());
                let split_boxes = pieces.base.len() > 1
                    && pieces
                        .base
                        .iter()
                        .all(|piece| piece.slot.is_none() && piece.maxlength_one);
                (pieces.base, false, false, comb || split_boxes)
            };
            if display.iter().any(|piece| piece.slot.is_some()) {
                display.sort_by_key(|piece| (piece.slot.unwrap_or(usize::MAX), piece.order));
            } else {
                display.sort_by_key(|piece| piece.order);
            }
            let values: Vec<String> = display.iter().map(|piece| piece.value.clone()).collect();
            let text = if decimal && values.len() == 2 {
                format!("{}.{}", values[0], values[1])
            } else if overflow {
                values.join("\n")
            } else {
                values.concat()
            };
            let font_size_pt = display
                .iter()
                .find(|piece| !piece.value.is_empty())
                .or_else(|| display.first())
                .and_then(|piece| effective_font_size(&fonts, piece));
            if display.iter().all(|piece| piece.value.is_empty()) {
                return None;
            }
            Some((
                cell,
                GoldenCell {
                    text,
                    font_size_pt,
                    slots: split.then_some(values),
                },
            ))
        })
        .collect()
}

struct OracleCapture {
    golden: GoldenSample,
    page_count: usize,
}

/// Whether `key` holds a text over some boxes of a comb that several items
/// share (`{key}@{first box}-{last box}`): native prints it whole over those
/// boxes. The oracle knows one text a comb and is not given them.
fn over_part_of_a_comb(key: &str) -> bool {
    key.contains('@')
}

fn oracle(sample: &bir_sheet_test_fixtures::PrintMapSample) -> Result<OracleCapture, String> {
    let mut fields = sample.fields.clone();
    fields.retain(|key, _| !over_part_of_a_comb(key));
    let document =
        bir_print::frozen_html::filled_document_with_report(sample.slug, &fields, None)?.html;
    Ok(OracleCapture {
        golden: GoldenSample {
            schema_version: 1,
            slug: sample.slug.to_string(),
            sample: sample.sample.clone(),
            unprinted_keys: bir_print::frozen_html::unprinted_keys(sample.slug, &fields)?,
            cells: golden_cells(&document),
        },
        page_count: document.matches("<div class=\"page").count(),
    })
}

fn oracle_samples(
    samples: &[bir_sheet_test_fixtures::PrintMapSample],
) -> Vec<Result<OracleCapture, String>> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(16)
        .min(samples.len());
    if workers <= 1 {
        return samples.iter().map(oracle).collect();
    }
    let chunk_size = samples.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = samples
            .chunks(chunk_size)
            .map(|chunk| scope.spawn(move || chunk.iter().map(oracle).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("oracle worker panicked"))
            .collect()
    })
}

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

fn golden_path(root: &Path, slug: &str, sample: &str) -> PathBuf {
    root.join(slug).join(format!("{}.json", sanitize(sample)))
}

#[test]
fn html_oracle_goldens_are_current() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let regenerate = std::env::var("BIR_SHEET_GOLDEN_UPDATE").is_ok();
    let samples = bir_sheet_test_fixtures::print_map_samples();
    assert!(!samples.is_empty());
    let slugs: BTreeSet<_> = samples.iter().map(|sample| sample.slug).collect();
    assert_eq!(slugs.len(), 44, "golden samples cover the 44 frozen sheets");

    let results = oracle_samples(&samples);
    let mut failures = Vec::new();
    let mut page_count_failures = Vec::new();
    let mut paths = BTreeSet::new();
    for (sample, result) in samples.iter().zip(results) {
        let capture = result.unwrap_or_else(|error| {
            panic!("{} {} oracle failed: {error}", sample.slug, sample.sample)
        });
        let actual = capture.golden;
        let path = golden_path(&root, sample.slug, &sample.sample);
        assert!(
            paths.insert(path.clone()),
            "golden filename collision: {}",
            path.display()
        );
        let json = format!("{}\n", serde_json::to_string_pretty(&actual).unwrap());
        if regenerate {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, json).unwrap();
            continue;
        }
        let expected = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("missing golden {}: {error}", path.display()));
        if expected != json {
            failures.push(format!("{} {}", sample.slug, sample.sample));
        }

        let sheet = bir_sheet::embedded_sheet(sample.slug).unwrap_or_else(|error| {
            panic!("{} {} sheet load: {error}", sample.slug, sample.sample)
        });
        let filled = bir_sheet::fill_sheet(&sheet, &sample.fields)
            .unwrap_or_else(|error| panic!("{} {} fill: {error}", sample.slug, sample.sample));
        let native_pages = bir_sheet::layout(&filled)
            .unwrap_or_else(|error| panic!("{} {} layout: {error}", sample.slug, sample.sample))
            .len();
        let departure = NATIVE_PAGE_COUNTS
            .iter()
            .find(|(slug, name, ..)| *slug == sample.slug && *name == sample.sample);
        if let Some((_, _, pages, why)) = departure {
            assert_eq!(
                native_pages, *pages,
                "{} {}: {why}",
                sample.slug, sample.sample
            );
            assert_ne!(
                native_pages, capture.page_count,
                "{} {}: stale NATIVE_PAGE_COUNTS entry ({why})",
                sample.slug, sample.sample
            );
        } else if native_pages != capture.page_count
            && native_pages != sheet.papers.iter().map(|p| p.pages.len()).sum::<usize>()
            && !grows_rows(&filled)
        {
            // A sample whose texts are longer than their boxes prints no
            // extra sheet, only the form's own pages, and one whose rows grow
            // the lettered pages they fill.
            page_count_failures.push(format!(
                "{} {}: native {native_pages}, oracle {}",
                sample.slug, sample.sample, capture.page_count
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} goldens differ; regenerate with BIR_SHEET_GOLDEN_UPDATE=1: {}",
        failures.len(),
        failures.join(", ")
    );
    assert!(
        page_count_failures.is_empty(),
        "{} page-count mismatches:\n{}",
        page_count_failures.len(),
        page_count_failures.join("\n")
    );
}

/// Whether a filled sheet prints rows added inside a table of the form (their
/// cells' ids carry the table's `+`).
fn grows_rows(filled: &bir_sheet::FilledSheet) -> bool {
    filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .any(|cell| cell.cell.id.contains('+'))
}

fn comparable_sheet_cell_id(id: &str) -> Option<String> {
    // Plain continuation tables are ordinary text in the HTML oracle, not
    // input cells, so the per-cell golden comparison cannot key them. Their
    // row values, oracle overflow shape and page counts are covered against
    // the HTML oracle by the gate harness test
    // `p2b_safety_tests::every_form_repeatable_schedule_prints_all_overflow_rows_in_flow_strips`.
    if id.starts_with("continuation-") {
        return None;
    }
    let Some(rest) = id.strip_prefix("page-continuation-s") else {
        return Some(id.to_string());
    };
    let Some((schedule, rest)) = rest.split_once("-p") else {
        return Some(id.to_string());
    };
    let Some((_, kind)) = rest.split_once('-') else {
        return Some(id.to_string());
    };
    if kind.starts_with("band-header-") {
        return Some(id.to_string());
    }
    if let Some(original) = kind.strip_prefix("total-") {
        return Some(format!("cont_tot_s{schedule}_{original}"));
    }
    Some(id.to_string())
}

/// What native prints, by cell, and the texts over some boxes of a comb: each
/// is one run without a box of its own beside the letters in the others.
fn sheet_cells(filled: &bir_sheet::FilledSheet) -> (BTreeMap<String, GoldenCell>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut over_parts = Vec::new();
    for paper in &filled.papers {
        for cell in paper
            .pages
            .iter()
            .flat_map(|page| &page.cells)
            .chain(paper.strips.iter().flat_map(|strip| &strip.cells))
        {
            let mut runs = cell.runs.clone();
            if runs.iter().any(|run| run.slot_index.is_some()) {
                let texts = runs.extract_if(.., |run| run.slot_index.is_none());
                over_parts.extend(texts.map(|run| run.text.text));
            }
            if runs.is_empty() || runs.iter().all(|run| run.text.text.is_empty()) {
                continue;
            }
            let decimal = runs.iter().any(|run| {
                run.input_id
                    .as_deref()
                    .is_some_and(|id| id.ends_with("-peso") || id.ends_with("-cents"))
            });
            let split = decimal
                || runs.iter().any(|run| run.slot_index.is_some())
                || (runs.len() > 1
                    && runs
                        .iter()
                        .all(|run| run.input_id.is_some() && run.slot_index.is_some()));
            if runs.iter().any(|run| run.slot_index.is_some()) {
                runs.sort_by(|a, b| {
                    (a.slot_index.unwrap_or(u32::MAX), a.text.x.to_bits())
                        .cmp(&(b.slot_index.unwrap_or(u32::MAX), b.text.x.to_bits()))
                });
            } else {
                runs.sort_by(|a, b| {
                    a.text
                        .y
                        .partial_cmp(&b.text.y)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then(
                            a.text
                                .x
                                .partial_cmp(&b.text.x)
                                .unwrap_or(std::cmp::Ordering::Equal),
                        )
                });
            }
            let values: Vec<String> = runs.iter().map(|run| run.text.text.clone()).collect();
            let text = if decimal && values.len() == 2 {
                format!("{}.{}", values[0], values[1])
            } else if runs.iter().any(|run| run.input_id.is_none()) {
                values.join("\n")
            } else {
                values.concat()
            };
            let font_size_pt = runs
                .iter()
                .find(|run| !run.text.text.is_empty())
                .or_else(|| runs.first())
                .map(|run| run.text.size);
            if let Some(id) = comparable_sheet_cell_id(&cell.cell.id) {
                out.insert(
                    id,
                    GoldenCell {
                        text,
                        font_size_pt,
                        slots: split.then_some(values),
                    },
                );
            }
        }
    }
    (out, over_parts)
}

/// Cells where native print departs from the HTML oracle because the HTML
/// print is wrong there (owner decision 2026-12-16: native is checked for
/// its own consistency, not against the HTML). Each entry pins the exact
/// text and size native prints: (sample, cell, native text, size pt, why).
/// Samples whose native print has a different page count from the oracle's:
/// form, sample, native pages, reason.
const NATIVE_PAGE_COUNTS: &[(&str, &str, usize, &str)] = &[
    (
        "2200an-2018",
        "2200AN-06302025",
        2,
        "the Others tax code fits its box beside the form's own XG, so no additional sheet lists it",
    ),
    (
        "1602q-2019",
        "1602Q-2025Q3",
        2,
        "the third page carries only its header, so it is not printed",
    ),
];

/// The boxes of the last pages that carry only their header, which are not
/// printed: the TIN and the name, which print on the form's other pages.
const HEADER_ONLY_PAGE_CELLS: &[(&str, &[&str])] = &[
    ("1601eq-2019", &["p2c5", "p2c6"]),
    ("1602q-2019", &["p3c5", "p3c6"]),
];

const NATIVE_DEPARTURES: &[(&str, &str, &str, f64, &str)] = &[
    (
        "2200P-03132025",
        "p2c100",
        "10,000.00",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03132025",
        "p2c101",
        "2,500.00",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03132025",
        "p2c102",
        "12,500.01",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03132025",
        "p2c108",
        "125,000.10",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03132025",
        "p2c244",
        "100.00",
        6.84,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03132025",
        "p2c245",
        "0.00",
        6.84,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03132025",
        "p2c247",
        "100.00",
        6.84,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03132025",
        "p2c248",
        "1,000.00",
        6.84,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03132025",
        "p2c376",
        "999",
        8.04,
        "a code typed after the form's printed prefix prints at the prefix's size",
    ),
    (
        "2200P-03132025",
        "p2c380",
        "BATAAN",
        7.98,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03132025",
        "p2c390",
        "998",
        8.04,
        "a code typed after the form's printed prefix prints at the prefix's size",
    ),
    (
        "2200P-03132025",
        "p2c405",
        "127,318.60",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03142025",
        "p2c100",
        "10,000.00",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03142025",
        "p2c101",
        "2,500.00",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03142025",
        "p2c102",
        "12,500.01",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03142025",
        "p2c108",
        "125,000.10",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "2200P-03142025",
        "p2c244",
        "100.00",
        6.84,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03142025",
        "p2c245",
        "0.00",
        6.84,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03142025",
        "p2c247",
        "100.00",
        6.84,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03142025",
        "p2c248",
        "1,000.00",
        6.84,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03142025",
        "p2c376",
        "999",
        8.04,
        "a code typed after the form's printed prefix prints at the prefix's size",
    ),
    (
        "2200P-03142025",
        "p2c380",
        "BATAAN",
        7.98,
        "the one-line values of one table row print at one size",
    ),
    (
        "2200P-03142025",
        "p2c405",
        "126,100.10",
        6.84,
        "values print in Arimo and amounts in one table row share one drawn-box size",
    ),
    (
        "1801-06052025",
        "p1c42",
        "X",
        6.58,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-06052025",
        "p1c44",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-06052025",
        "p1c47",
        "X",
        6.58,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-06052025",
        "p1c49",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-06052025",
        "p1c53",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09152025",
        "p1c42",
        "X",
        6.58,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09152025",
        "p1c44",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09152025",
        "p1c47",
        "X",
        6.58,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09152025",
        "p1c49",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09152025",
        "p1c53",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09162025",
        "p1c42",
        "X",
        6.58,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09162025",
        "p1c44",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09162025",
        "p1c47",
        "X",
        6.58,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09162025",
        "p1c49",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1801-09162025",
        "p1c53",
        "X",
        6.76,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "2550M-062022",
        "p1c25",
        "X",
        8.83,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "2550M-062022",
        "p1c4",
        "X",
        7.44,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "2550M-072022",
        "p1c25",
        "X",
        8.83,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "2550M-072022",
        "p1c5",
        "X",
        7.44,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "2550M-082022",
        "p1c25",
        "X",
        8.83,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "2550M-082022",
        "p1c5",
        "X",
        7.44,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "2550M-092022",
        "p1c25",
        "X",
        8.83,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "2550M-092022",
        "p1c5",
        "X",
        7.44,
        "the X of a checked box keeps 0.75 pt from the lines of the box the form draws for it",
    ),
    (
        "1702MX-1225",
        "p1c162b",
        "X",
        9.0,
        "BIR's page shows this box as a picture; the oracle has no input there",
    ),
    (
        "1702MX-1225-sched6",
        "p1c162b",
        "X",
        9.0,
        "BIR's page shows this box as a picture; the oracle has no input there",
    ),
];

/// The oracle cells with the sheet's `without_prefix` rewrites applied. The
/// oracle printed the whole typed code in a box that prints the code's prefix
/// itself; native prints what follows the prefix, at the box's own type size
/// (the fit, the size and the blank box are pinned in
/// `tests/printed_code_prefix.rs`).
fn with_printed_prefixes_dropped(
    data: &bir_sheet::SheetData,
    expected: &BTreeMap<String, GoldenCell>,
) -> BTreeMap<String, GoldenCell> {
    let mut expected = expected.clone();
    for rewrite in &data.writer_cells.rewrites {
        let bir_sheet::derived::WriterRewrite::WithoutPrefix { prefix } = &rewrite.rewrite else {
            continue;
        };
        let cells = data
            .writer_cells
            .joins
            .iter()
            .filter(|join| join.writer_key == rewrite.writer_key)
            .flat_map(|join| &join.html_ids);
        for cell in cells {
            let Some(oracle) = expected.get(cell).cloned() else {
                continue;
            };
            let rest = oracle
                .text
                .strip_prefix(prefix.as_str())
                .unwrap_or(&oracle.text);
            if rest.is_empty() {
                expected.remove(cell);
                continue;
            }
            let own_size = data
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .find(|candidate| candidate.id == *cell)
                .and_then(|candidate| candidate.inputs.first())
                .map(|input| input.style.size);
            expected.insert(
                cell.clone(),
                GoldenCell {
                    text: rest.to_string(),
                    font_size_pt: own_size,
                    slots: oracle.slots,
                },
            );
        }
    }
    expected
}

/// The boxes and blanks BIR's page draws that the oracle has no input for:
/// form, cell, print key. Native prints the key's value there.
const BOXES_WITHOUT_AN_ORACLE: &[(&str, &str, &str)] = &[
    ("1701ms-2024", "p1c286", "frm1701MS:printedName"),
    (
        "1701ms-2024",
        "p1c286b",
        "frm1701MS:authorizeRepresentative",
    ),
    ("1702mx-2018c", "p1c17", "derived:atc_description"),
    ("1702rt-2018c", "p1c17", "derived:atc_description"),
    ("2550m-2007", "p1c23", "derived:line:tax_relief_specify"),
    ("2550m-2007", "p2c153", "derived:sched1_industry1"),
    ("2550m-2007", "p2c0", "derived:sched1_industry2"),
    ("2550m-2007", "p2c4", "derived:sched1_industry3"),
    ("2550m-2007", "p2c8", "derived:sched1_industry4"),
    ("2550m-2007", "p2c217b", "txtInputTaxnotDirectSched4"),
    ("2550m-2007", "p2c223b", "txtAmountInputnotDirectSched5"),
    ("2550q-2024", "p2c254b", "frm2550qv2024:sched2VatExemptSale"),
    ("2550q-2024", "p2c256b", "frm2550qv2024:sched2TotalSales"),
    (
        "2550q-2024",
        "p2c254c",
        "frm2550qv2024:sched2AmountInputTax",
    ),
];

/// The oracle cells with what native prints in [`BOXES_WITHOUT_AN_ORACLE`],
/// after checking that it is the key's value, in capitals and on as many
/// lines as it needs. Notes in `printed` each of them that prints.
fn with_boxes_without_an_oracle(
    slug: &str,
    fields: &BTreeMap<String, String>,
    mut expected: BTreeMap<String, GoldenCell>,
    actual: &BTreeMap<String, GoldenCell>,
    printed: &mut BTreeSet<(&'static str, &'static str)>,
) -> BTreeMap<String, GoldenCell> {
    for (form, cell, key) in BOXES_WITHOUT_AN_ORACLE {
        if *form != slug {
            continue;
        }
        let oracle = expected.get(*cell);
        assert!(
            oracle.is_none(),
            "{slug} {cell}: the oracle prints {oracle:?}"
        );
        let value = fields.get(*key).map_or("", |value| value.trim());
        let native = actual.get(*cell);
        let text = native.map_or("", |native| native.text.as_str());
        assert_eq!(
            without_spaces(text),
            without_spaces(&value.to_ascii_uppercase()),
            "{slug} {cell}: {key}"
        );
        if let Some(native) = native {
            expected.insert((*cell).to_string(), native.clone());
            printed.insert((*form, *cell));
        }
    }
    expected
}

/// The oracle has one cell for the two tick boxes of a question, the sheet one
/// for each: both keep the names of their inputs.
fn with_a_cell_for_each_tick(
    data: &bir_sheet::SheetData,
    mut expected: BTreeMap<String, GoldenCell>,
) -> BTreeMap<String, GoldenCell> {
    let pages = data.papers.iter().flat_map(|paper| &paper.pages);
    let cells: Vec<_> = pages.flat_map(|page| &page.cells).collect();
    for second in &cells {
        let Some(first) = second.id.strip_suffix('b') else {
            continue;
        };
        // Which of the oracle's two inputs a cell has.
        let place = |cell: &bir_sheet::CellData| {
            let input = cell.inputs.first()?.id.strip_prefix(first)?;
            input.strip_prefix("-i")?.parse::<usize>().ok()
        };
        let named = cells.iter().find(|cell| cell.id == first);
        let (Some(one), Some(other)) = (named.and_then(|cell| place(cell)), place(second)) else {
            continue;
        };
        let Some(both) = expected.remove(first) else {
            continue;
        };
        let texts = both.slots.unwrap_or_default();
        assert_eq!(texts.len(), 2, "{first}: {texts:?}");
        for (id, at) in [(first, one), (second.id.as_str(), other)] {
            if !texts[at].is_empty() {
                let tick = GoldenCell {
                    text: texts[at].clone(),
                    font_size_pt: both.font_size_pt,
                    slots: None,
                };
                expected.insert(id.to_string(), tick);
            }
        }
    }
    expected
}

/// The least a text goes down in size to stay on one line, of its own size.
const ONE_LINE_SHRINK: f64 = 0.88;

/// The cells `with_shared_sizes` let print smaller, by the reason.
#[derive(Default, Debug)]
struct SharedSizes {
    one_line: usize,
    same_row: usize,
    same_column: usize,
}

/// The oracle cells with the size native prints where it prints the oracle's
/// text smaller: to keep the text on its one line, or at the one size that the
/// values of its row or its column share. Another value of that same row or
/// column then has the size too; one elsewhere on the page is no reason.
fn with_shared_sizes(
    data: &bir_sheet::SheetData,
    mut expected: BTreeMap<String, GoldenCell>,
    actual: &BTreeMap<String, GoldenCell>,
    counts: &mut SharedSizes,
) -> BTreeMap<String, GoldenCell> {
    let mut places = BTreeMap::new();
    let pages = data.papers.iter().flat_map(|paper| &paper.pages);
    for (page, cells) in pages.map(|page| &page.cells).enumerate() {
        for cell in cells {
            places.insert(cell.id.as_str(), (page, cell.x, cell.y, cell.w, cell.h));
        }
    }
    let near = |a: f64, b: f64| (a - b).abs() <= 1.0;
    for (id, native) in actual {
        let Some(oracle) = expected.get_mut(id) else {
            continue;
        };
        let (Some(size), Some(was)) = (native.font_size_pt, oracle.font_size_pt) else {
            continue;
        };
        let plain = native.slots.is_none() && oracle.slots.is_none();
        if !plain || native.text != oracle.text || size >= was {
            continue;
        }
        let own = places.get(id.as_str());
        let shared = |same: &dyn Fn(&Place, &Place) -> bool| {
            actual.iter().any(|(other, cell)| {
                other != id
                    && cell.slots.is_none()
                    && cell
                        .font_size_pt
                        .is_some_and(|its| (its - size).abs() < 0.006)
                    && own
                        .zip(places.get(other.as_str()))
                        .is_some_and(|(own, other)| own.0 == other.0 && same(own, other))
            })
        };
        if size >= was * ONE_LINE_SHRINK - 0.006 {
            counts.one_line += 1;
        } else if shared(&|a, b| near(a.2, b.2) && near(a.4, b.4)) {
            counts.same_row += 1;
        } else if shared(&|a, b| near(a.1, b.1) && near(a.3, b.3)) {
            counts.same_column += 1;
        } else {
            continue;
        }
        oracle.font_size_pt = native.font_size_pt;
    }
    expected
}

/// The page of a cell and its left edge, top, width and height.
type Place = (usize, f64, f64, f64, f64);

/// Cells where the taxpayer types a peso amount as a plain number and native
/// prints it like the amounts beside it: grouped in thousands, with two
/// decimals where the form prints centavos. The oracle HTML shows the digits
/// as typed. Each entry names a sample, whether its form prints centavos, and
/// the cells by id; a continuation row's clone of a cell (`cont_..._<id>`)
/// counts as that cell.
const TYPED_AMOUNT_CELLS: &[(&str, bool, &[&str])] = &[
    ("1702MX-0625-fiscal", false, &["p3c51", "p3c53"]),
    (
        "1702MX-1225",
        false,
        &[
            "p2c163", "p2c165", "p2c191", "p2c193", "p3c50", "p3c51", "p3c52", "p3c53", "p3c62",
            "p3c63", "p3c148", "p3c149",
        ],
    ),
    (
        "1702MX-1225-sched6",
        false,
        &[
            "p2c163", "p2c165", "p2c191", "p2c193", "p3c50", "p3c51", "p3c52", "p3c53", "p3c62",
            "p3c63", "p3c148", "p3c149",
        ],
    ),
    ("1800-03102025", true, &["p2c179", "p2c180"]),
    (
        "1800-03112025",
        true,
        &[
            "p2c179", "p2c180", "p2c184", "p2c185", "p2c189", "p2c190", "p2c194", "p2c195",
            "p2c199", "p2c200", "p2c204", "p2c205", "p2c209", "p2c210",
        ],
    ),
    (
        "1801-06052025",
        true,
        &["p2c115", "p2c116", "p2c142", "p2c143"],
    ),
    (
        "1801-09152025",
        true,
        &["p2c115", "p2c116", "p2c119", "p2c120", "p2c142", "p2c143"],
    ),
    (
        "1801-09162025",
        true,
        &[
            "p2c115", "p2c116", "p2c119", "p2c120", "p2c142", "p2c143", "p2c151", "p2c152",
        ],
    ),
];

/// A number typed without separators, as native prints a peso amount.
fn typed_amount_print(typed: &str, centavos: bool) -> Option<String> {
    let (whole, cents) = typed.split_once('.').unwrap_or((typed, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let plain = !whole.is_empty()
        && digits(whole)
        && digits(cents)
        && cents.len() <= 2
        && !typed.ends_with('.')
        && (whole.len() == 1 || !whole.starts_with('0'))
        && (centavos || cents.is_empty());
    if !plain {
        return None;
    }
    let mut print = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            print.push(',');
        }
        print.push(digit);
    }
    if centavos {
        print.push_str(&format!(".{cents:0<2}"));
    }
    Some(print)
}

/// The oracle cells with each typed amount of this sample as native prints
/// it, where native prints exactly that amount. Its size is compared apart.
fn with_typed_amounts(
    sample: &str,
    mut expected: BTreeMap<String, GoldenCell>,
    actual: &BTreeMap<String, GoldenCell>,
    matched: &mut BTreeSet<(&'static str, &'static str)>,
) -> BTreeMap<String, GoldenCell> {
    for (name, centavos, cells) in TYPED_AMOUNT_CELLS
        .iter()
        .filter(|(name, ..)| *name == sample)
    {
        for cell in *cells {
            let clone = format!("_{cell}");
            let ids: Vec<String> = expected
                .keys()
                .filter(|id| *id == cell || (id.starts_with("cont_") && id.ends_with(&clone)))
                .cloned()
                .collect();
            for id in ids {
                let oracle = &expected[&id];
                let (Some(print), Some(native)) =
                    (typed_amount_print(&oracle.text, *centavos), actual.get(&id))
                else {
                    continue;
                };
                if print != oracle.text
                    && native.text == print
                    && native.slots.is_none()
                    && oracle.slots.is_none()
                {
                    matched.insert((*name, *cell));
                    if let Some(oracle) = expected.get_mut(&id) {
                        oracle.text = print;
                    }
                }
            }
        }
    }
    expected
}

/// Cells where the oracle prints an amount in its comb and native prints the
/// same figures as one line of text, because another amount of its table row
/// prints as text: a line of text never stands beside a comb (owner rule,
/// 2026-12-20; `uniform_text_columns` pins it on every page). Each entry names
/// a sample and the cells by id.
const ROW_SIBLING_TEXT_CELLS: &[(&str, &[&str])] = &[
    ("1700-2025", &["p2c115", "p2c99"]),
    (
        "1700-2025-joint",
        &[
            "p2c103", "p2c115", "p2c119", "p2c14", "p2c20", "p2c26", "p2c29", "p2c99",
        ],
    ),
    (
        "1701-122025",
        &[
            "p1c100", "p1c103", "p1c106", "p1c109", "p1c112", "p1c115", "p1c88", "p1c91", "p1c94",
            "p1c97", "p2c102", "p2c105", "p2c108", "p2c111", "p2c115", "p2c118", "p2c121",
            "p2c124", "p2c128", "p2c131", "p2c137", "p2c142", "p2c145", "p2c148", "p2c151",
            "p2c154", "p2c157", "p2c69", "p2c75", "p2c78", "p2c85", "p2c88", "p2c91", "p2c94",
            "p2c99", "p4c67", "p4c70", "p4c73", "p4c76", "p4c79", "p4c82", "p4c85", "p4c88",
            "p4c91", "p4c94",
        ],
    ),
    (
        "1701-122025-joint",
        &[
            "p2c101", "p2c104", "p2c107", "p2c110", "p2c114", "p2c117", "p2c120", "p2c123",
            "p2c127", "p2c130", "p2c136", "p2c141", "p2c144", "p2c147", "p2c150", "p2c153",
            "p2c156", "p2c98", "p3c100", "p3c103", "p3c13", "p3c19", "p3c22", "p3c25", "p3c28",
            "p3c31", "p3c34", "p3c37", "p3c40", "p3c43", "p3c46", "p3c49", "p3c52", "p3c55",
            "p3c58", "p3c61", "p3c64", "p3c67", "p3c70", "p3c73", "p3c76", "p3c79", "p3c82",
            "p3c87", "p3c91", "p3c95",
        ],
    ),
    (
        "1701Q-2025Q2",
        &[
            "p2c15", "p2c18", "p2c21", "p2c25", "p2c29", "p2c32", "p2c35", "p2c38", "p2c41",
            "p2c44", "p2c47", "p2c50", "p2c53", "p2c56", "p2c59", "p2c62", "p2c65", "p2c68",
            "p2c71",
        ],
    ),
];

fn without_spaces(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .to_uppercase()
}

/// Puts in each text that the oracle shortens ("...") or breaks into other
/// lines and native prints whole on the lines it takes, after checking that
/// native prints a whole value of the return there. Returns how many there are.
fn with_long_texts(
    expected: &mut BTreeMap<String, GoldenCell>,
    actual: &BTreeMap<String, GoldenCell>,
    fields: &BTreeMap<String, String>,
) -> usize {
    let values: BTreeSet<String> = fields.values().map(|value| without_spaces(value)).collect();
    let mut found = 0;
    for (id, native) in actual {
        let Some(oracle) = expected.get_mut(id) else {
            continue;
        };
        let (print, was) = (without_spaces(&native.text), without_spaces(&oracle.text));
        let whole = match was.strip_suffix("...") {
            Some(start) => print.starts_with(start) && values.contains(&print),
            None => native.text != oracle.text && print == was,
        };
        if whole && native != oracle {
            oracle.clone_from(native);
            found += 1;
        }
    }
    found
}

/// The figures of an amount, whatever its spacing and grouping.
fn figures(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_ascii_digit() || matches!(ch, '-' | '(' | ')' | '.'))
        .collect()
}

fn with_row_siblings_as_text(
    sample: &str,
    mut expected: BTreeMap<String, GoldenCell>,
    actual: &BTreeMap<String, GoldenCell>,
    matched: &mut BTreeSet<(&'static str, &'static str)>,
) -> BTreeMap<String, GoldenCell> {
    for (name, cells) in ROW_SIBLING_TEXT_CELLS
        .iter()
        .filter(|(name, _)| *name == sample)
    {
        for cell in *cells {
            let (Some(oracle), Some(native)) = (expected.get(*cell), actual.get(*cell)) else {
                continue;
            };
            if oracle.slots.is_some()
                && native.slots.is_none()
                && figures(&oracle.text) == figures(&native.text)
                && native.font_size_pt == oracle.font_size_pt
            {
                matched.insert((*name, *cell));
                expected.insert((*cell).to_string(), native.clone());
            }
        }
    }
    expected
}

/// The oracle cells with each native departure for this sample put in,
/// after checking native prints exactly the pinned text and size there
/// and that the pinned cell has no comb slots.
fn with_native_departures(
    sample: &str,
    expected: &BTreeMap<String, GoldenCell>,
    actual: &BTreeMap<String, GoldenCell>,
    matched: &mut BTreeSet<(&'static str, &'static str)>,
) -> BTreeMap<String, GoldenCell> {
    let mut expected = expected.clone();
    for (name, cell, text, size, why) in NATIVE_DEPARTURES
        .iter()
        .filter(|(name, ..)| *name == sample)
    {
        let native = actual
            .get(*cell)
            .unwrap_or_else(|| panic!("{sample} {cell}: no native value ({why})"));
        assert_eq!(native.text, *text, "{sample} {cell}: {why}");
        let native_size = native.font_size_pt.unwrap_or_default();
        assert!(
            (native_size - size).abs() < 0.006,
            "{sample} {cell}: {native_size} pt, not {size} ({why})"
        );
        assert!(
            native.slots.is_none(),
            "{sample} {cell}: native departure must not be a comb cell ({why})"
        );
        matched.insert((*name, *cell));
        expected.insert((*cell).to_string(), native.clone());
    }
    expected
}

/// The oracle leaves the digits BIR prints in a comb's closing boxes, which
/// have no input: a head-office branch's zeros, 1702-Q's rates. Native prints
/// the value there, a branch of `00000` included, so those combs hold what
/// the return files and nothing else.
fn with_values_in_closing_boxes(
    data: &bir_sheet::SheetData,
    fields: &BTreeMap<String, String>,
    mut expected: BTreeMap<String, GoldenCell>,
    actual: &BTreeMap<String, GoldenCell>,
) -> BTreeMap<String, GoldenCell> {
    for cell in data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
    {
        let bare = cell
            .comb_slots
            .iter()
            .filter(|slot| slot.input.is_none())
            .count();
        let filed = match (cell.comb_slots.len(), bare) {
            (14, 5) | (2, 1) | (12, 3) => fields.get(&cell.writer_key),
            // `branch_tests` pins which branch key these five boxes hold.
            (5, 5) => fields.iter().find_map(|(key, value)| {
                let key = key.to_ascii_lowercase();
                let names_a_branch = ["branch", "tin4", "tinc4"]
                    .iter()
                    .any(|part| key.contains(part));
                (names_a_branch
                    && actual
                        .get(&cell.id)
                        .is_some_and(|native| native.text == *value))
                .then_some(value)
            }),
            _ => None,
        };
        if let (Some(filed), Some(native)) = (filed, actual.get(&cell.id))
            && native.text == *filed
        {
            expected.insert(cell.id.clone(), native.clone());
        }
    }
    expected
}

fn diff_cells(
    expected: &BTreeMap<String, GoldenCell>,
    actual: &BTreeMap<String, GoldenCell>,
) -> Vec<String> {
    let mut out = Vec::new();
    for key in expected
        .keys()
        .chain(actual.keys())
        .collect::<BTreeSet<_>>()
    {
        let e = expected.get(key);
        let a = actual.get(key);
        if e != a {
            out.push(format!("{key}: expected {e:?}, actual {a:?}"));
            if out.len() == 5 {
                break;
            }
        }
    }
    out
}

/// Keys a grown sample fills that no cell prints under that key: the sheet,
/// the key with its numbers left open, and what prints the value instead (or
/// why it is no value of the paper).
const GROWN_UNPRINTED: &[(&str, &str, &str)] = &[
    ("1600-pt-2018", "AtcCode{n}", "a tick of the ATC popup"),
    ("1600-vt-2018", "AtcCode{n}", "a tick of the ATC popup"),
    ("1600wp-2010", "AtcCd{n}", "a tick of the ATC popup"),
    ("1600wp-2010", "SchedIIAtcCde{n}", "a tick of the ATC popup"),
    ("1601eq-2019", "AtcCode{n}", "a tick of the ATC popup"),
    (
        "1700-2018",
        "frm{n}:txtPg{n}ISched{n}c_{n}_{n}REG",
        "derived:amount_sched1_4_{n}c",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}ISched{n}d_{n}_{n}CIFR",
        "derived:amount_sched1_4_{n}d",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}ISched{n}e_{n}_{n}TW",
        "derived:amount_sched1_4_{n}e",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}I{n}PartVIEmployerBranchCode",
        "the derived employer TIN",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}I{n}PartVIEmployerTIN{n}",
        "the derived employer TIN",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}I{n}_{n}PartVIEmployerBranchCode",
        "derived:employer4_{n}_tin",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}I{n}_{n}PartVIEmployerTIN{n}",
        "derived:employer4_{n}_tin",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}Pt{n}I{n}SubtotalC",
        "the popup's subtotal: row 4's own amount",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}Pt{n}I{n}SubtotalD",
        "the popup's subtotal: row 4's own amount",
    ),
    (
        "1700-2018",
        "frm{n}:txtPg{n}Pt{n}I{n}SubtotalE",
        "the popup's subtotal: row 4's own amount",
    ),
    (
        "1701a-2018",
        "frm{n}A:txtCtrmodalPartIVA",
        "how many rows the popup holds",
    ),
    (
        "1701a-2018",
        "frm{n}A:txtCtrmodalPartIVB",
        "how many rows the popup holds",
    ),
    (
        "1701a-2018",
        "frm{n}A:txtDisabledInputs",
        "the state of the page",
    ),
    (
        "1701a-2018",
        "frm{n}A:txtEnabledLinks",
        "the state of the page",
    ),
    (
        "1701a-2018",
        "frm{n}A:txtmodalPartIVA_C{n}",
        "the popup's subtotal: item 42's own amount",
    ),
    (
        "1701a-2018",
        "frm{n}A:txtmodalPartIVA_{n}C{n}",
        "derived:amount:txtmodalPartIVA_{n}C{n}",
    ),
    (
        "1701a-2018",
        "frm{n}A:txtmodalPartIVB_C{n}",
        "the popup's subtotal: item 51's own amount",
    ),
    (
        "1701a-2018",
        "frm{n}A:txtmodalPartIVB_{n}C{n}",
        "derived:amount:txtmodalPartIVB_{n}C{n}",
    ),
    (
        "2000-ot-2018",
        "frm{n}OT:txtTransactionDate",
        "the date's own parts",
    ),
    (
        "2200s-2018",
        "frm{n}S:sched{n}Chk{n}",
        "the box that marks a row for removal",
    ),
    ("2550q-2024", "dateFiled", "when the return was filed"),
    (
        "2552-2018",
        "Pg{n}Pt{n}Sch{n}PopLength",
        "how many rows the popup holds",
    ),
    (
        "2552-2018",
        "Pg{n}Pt{n}Sch{n}SubTotal",
        "the popup's subtotal: row 5's own tax due",
    ),
];

/// `key` with each of its numbers left open: `txtAtcCd6` is `txtAtcCd{n}`.
fn with_row_open(key: &str) -> String {
    let mut open = String::new();
    let mut in_number = false;
    for c in key.chars() {
        if c.is_ascii_digit() {
            if !in_number {
                open.push_str("{n}");
            }
        } else {
            open.push(c);
        }
        in_number = c.is_ascii_digit();
    }
    open
}

#[test]
fn sheet_fill_matches_html_oracle_goldens() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let samples = bir_sheet_test_fixtures::print_map_samples();
    let all_forms: BTreeSet<&str> = samples.iter().map(|sample| sample.slug).collect();
    let mut failed_forms = BTreeSet::new();
    let mut failures = Vec::new();
    let mut errors = Vec::new();
    let mut matched_departures = BTreeSet::new();
    let mut matched_typed_amounts = BTreeSet::new();
    let mut matched_row_siblings = BTreeSet::new();
    let mut matched_unprinted = BTreeSet::new();
    let mut without_an_oracle = BTreeSet::new();
    let mut unnamed_unprinted = BTreeSet::new();
    let mut long_texts = 0usize;
    let mut texts_over_parts = 0usize;
    let mut shared_sizes = SharedSizes::default();
    for sample in &samples {
        let path = golden_path(&root, sample.slug, &sample.sample);
        let expected_json = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("missing golden {}: {error}", path.display()));
        let expected: GoldenSample = serde_json::from_str(&expected_json).unwrap();
        let data = match bir_sheet::embedded_sheet(sample.slug) {
            Ok(data) => data,
            Err(error) => {
                errors.push(format!(
                    "{} {}: sheet load {error}",
                    sample.slug, sample.sample
                ));
                continue;
            }
        };
        let filled = match bir_sheet::fill::fill(&data, &sample.fields) {
            Ok(filled) => filled,
            Err(error) => {
                errors.push(format!("{} {}: fill {error}", sample.slug, sample.sample));
                continue;
            }
        };
        let print_state =
            bir_sheet::PrintState::new(sample.slug, 1, sample.fields.clone(), None, false)
                .unwrap_or_else(|error| {
                    panic!("{} {}: print state {error}", sample.slug, sample.sample)
                });
        let structured = bir_sheet::filled_for(&print_state).unwrap_or_else(|error| {
            panic!("{} {}: structured fill {error}", sample.slug, sample.sample)
        });
        assert_eq!(
            structured, filled,
            "{} {}: filled_for must consume exactly the HTML fill input",
            sample.slug, sample.sample
        );
        let (mut actual, over_parts) = sheet_cells(&filled);
        let mut oracle_cells = with_printed_prefixes_dropped(&data, &expected.cells);
        // Rows added to a table print inside it (the grow tests place each
        // of their values), where the oracle continues them on an extra
        // sheet: such a sample compares the form's own cells, leaving out
        // the oracle's extra sheet and native's added rows and the header
        // copies of the lettered pages they fill.
        // A text too long for its box prints whole in it, where the oracle
        // shortens it and lists it on the extra sheet.
        let grown = actual.keys().any(|id| id.contains('+'));
        oracle_cells
            .retain(|id, _| !id.starts_with("cont_") && !id.starts_with("page-continuation"));
        long_texts += with_long_texts(&mut oracle_cells, &actual, &sample.fields);
        if grown {
            actual.retain(|id, _| !id.contains('+') && !id.contains('@'));
        }
        for (slug, cells) in HEADER_ONLY_PAGE_CELLS {
            for cell in cells.iter().filter(|_| *slug == sample.slug) {
                assert!(
                    oracle_cells.remove(*cell).is_some(),
                    "{slug}: the oracle prints no {cell}"
                );
            }
        }
        let expected_cells = with_native_departures(
            &sample.sample,
            &oracle_cells,
            &actual,
            &mut matched_departures,
        );
        let expected_cells = with_typed_amounts(
            &sample.sample,
            expected_cells,
            &actual,
            &mut matched_typed_amounts,
        );
        let expected_cells = with_shared_sizes(&data, expected_cells, &actual, &mut shared_sizes);
        let expected_cells = with_row_siblings_as_text(
            &sample.sample,
            expected_cells,
            &actual,
            &mut matched_row_siblings,
        );
        let expected_cells =
            with_values_in_closing_boxes(&data, &sample.fields, expected_cells, &actual);
        let expected_cells = with_a_cell_for_each_tick(&data, expected_cells);
        let expected_cells = with_boxes_without_an_oracle(
            sample.slug,
            &sample.fields,
            expected_cells,
            &actual,
            &mut without_an_oracle,
        );
        let mut cell_diff = diff_cells(&expected_cells, &actual);
        let mut printed: Vec<String> = over_parts.iter().map(|text| without_spaces(text)).collect();
        let mut wanted: Vec<String> = sample
            .fields
            .iter()
            .filter(|(key, _)| over_part_of_a_comb(key))
            .map(|(_, text)| without_spaces(text))
            .collect();
        printed.sort();
        wanted.sort();
        texts_over_parts += wanted.len();
        if printed != wanted {
            cell_diff.push(format!("over a part of a comb {printed:?}, not {wanted:?}"));
        }
        let unprinted = bir_sheet::fill::unprinted_keys(&data, &sample.fields)
            .unwrap_or_else(|error| panic!("{} {}: coverage {error}", sample.slug, sample.sample));
        // A grown sample prints its added rows' keys, which the oracle left
        // to its extra sheet: it leaves no key unprinted that the oracle
        // printed, and one the oracle left out as well is no reason to: each
        // is named in GROWN_UNPRINTED with what prints its value.
        let coverage_diff = if grown {
            let unnamed: Vec<&String> = unprinted
                .iter()
                .filter(|key| {
                    let row_left_open = with_row_open(key);
                    let named = GROWN_UNPRINTED.iter().find(|(slug, template, _)| {
                        *slug == sample.slug && *template == row_left_open
                    });
                    if let Some((slug, template, _)) = named {
                        matched_unprinted.insert((*slug, *template));
                    }
                    named.is_none()
                })
                .collect();
            for key in &unnamed {
                unnamed_unprinted.insert(format!("{} {}", sample.slug, with_row_open(key)));
            }
            !unnamed.is_empty()
        } else {
            let own_box = |key: &String| {
                let mut boxes = BOXES_WITHOUT_AN_ORACLE.iter();
                boxes.any(|(form, _, printed)| *form == sample.slug && printed == key)
            };
            let left = expected.unprinted_keys.iter().filter(|key| !own_box(key));
            !left.eq(unprinted.iter())
        };
        if !cell_diff.is_empty() || coverage_diff {
            failed_forms.insert(sample.slug);
            let mut detail = format!("{} {}", sample.slug, sample.sample);
            if !cell_diff.is_empty() {
                detail.push_str(&format!("; cells {}", cell_diff.join(" | ")));
            }
            if coverage_diff {
                detail.push_str(&format!(
                    "; unprinted expected {:?}, actual {:?}",
                    expected.unprinted_keys, unprinted
                ));
            }
            failures.push(detail);
        }
    }
    let forms_passing = all_forms.len().saturating_sub(failed_forms.len());
    eprintln!("forms passing: {forms_passing}/44, {long_texts} long texts whole");
    eprintln!("smaller than the oracle: {shared_sizes:?}");
    let left_out: Vec<_> = BOXES_WITHOUT_AN_ORACLE
        .iter()
        .filter(|(form, cell, _)| !without_an_oracle.contains(&(*form, *cell)))
        .collect();
    eprintln!("boxes without an oracle that no sample fills: {left_out:?}");
    assert!(
        without_an_oracle.len() > 6,
        "few boxes without an oracle print: {without_an_oracle:?}"
    );
    assert!(long_texts > 0, "no sample prints a long text");
    assert!(
        texts_over_parts > 0,
        "no sample prints a text over a part of a comb"
    );
    assert!(
        errors.is_empty(),
        "{} fills failed: {}",
        errors.len(),
        errors[..errors.len().min(8)].join(
            "
"
        )
    );
    std::fs::write(
        std::env::temp_dir().join("laneb-fill-diff.txt"),
        failures.join("\n"),
    )
    .unwrap();
    let unmatched_departures: Vec<_> = NATIVE_DEPARTURES
        .iter()
        .filter(|(sample, cell, ..)| !matched_departures.contains(&(*sample, *cell)))
        .map(|(sample, cell, ..)| format!("{sample} {cell}"))
        .collect();
    assert!(
        unmatched_departures.is_empty(),
        "stale NATIVE_DEPARTURES entries matched no sample: {unmatched_departures:?}"
    );
    assert!(
        unnamed_unprinted.is_empty(),
        "keys of grown samples print nowhere:\n{}",
        unnamed_unprinted
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    let stale_unprinted: Vec<_> = GROWN_UNPRINTED
        .iter()
        .filter(|(slug, template, _)| !matched_unprinted.contains(&(*slug, *template)))
        .collect();
    assert!(
        stale_unprinted.is_empty(),
        "stale GROWN_UNPRINTED entries matched no sample: {stale_unprinted:?}"
    );
    let unmatched_typed_amounts: Vec<_> = TYPED_AMOUNT_CELLS
        .iter()
        .flat_map(|(sample, _, cells)| cells.iter().map(move |cell| (*sample, *cell)))
        .filter(|entry| !matched_typed_amounts.contains(entry))
        .map(|(sample, cell)| format!("{sample} {cell}"))
        .collect();
    assert!(
        failures.is_empty(),
        "{} samples differ: {}",
        failures.len(),
        failures[..failures.len().min(8)].join(
            "
"
        )
    );
    assert!(
        unmatched_typed_amounts.is_empty(),
        "stale TYPED_AMOUNT_CELLS entries matched no cell: {unmatched_typed_amounts:?}"
    );
    let unmatched_row_siblings: Vec<_> = ROW_SIBLING_TEXT_CELLS
        .iter()
        .flat_map(|(sample, cells)| cells.iter().map(move |cell| (*sample, *cell)))
        .filter(|entry| !matched_row_siblings.contains(entry))
        .map(|(sample, cell)| format!("{sample} {cell}"))
        .collect();
    assert!(
        unmatched_row_siblings.is_empty(),
        "stale ROW_SIBLING_TEXT_CELLS entries matched no cell: {unmatched_row_siblings:?}"
    );
}
