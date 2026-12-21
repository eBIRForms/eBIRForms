//! The lines of every continuation ("Add'l Sheet") page of every filled
//! sample keep the form's frames: a frame is closed at its own weight, a
//! line is copied whole, one boundary is one line, and nothing is drawn under
//! a frame's bottom.

use std::collections::{BTreeMap, BTreeSet};

use bir_sheet::{Op, RuleData};

/// Frame lines are 1.44 pt on the sheets; row lines 0.24 to 0.96 pt.
const FRAME_WEIGHT: f64 = 1.0;

#[derive(Clone, Copy, Debug)]
struct Line {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Line {
    fn across(&self) -> bool {
        self.w >= self.h
    }
}

fn ink(fill: &str) -> bool {
    let hex = fill.trim().trim_start_matches('#');
    hex.len() == 6
        && fill.trim().starts_with('#')
        && (0..3)
            .map(|i| u32::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(255))
            .sum::<u32>()
            < 384
}

fn as_line(x: f64, y: f64, w: f64, h: f64) -> Option<Line> {
    let (x, w) = if w < 0.0 { (x + w, -w) } else { (x, w) };
    let (y, h) = if h < 0.0 { (y + h, -h) } else { (y, h) };
    (w.min(h) <= 3.0 && w.max(h) >= 0.3).then_some(Line { x, y, w, h })
}

fn page_lines(ops: &[Op]) -> Vec<Line> {
    ops.iter()
        .filter_map(|op| match op {
            Op::Rect(rect)
                if ink(&rect.fill)
                    && rect.matrix[1].abs() < 1e-9
                    && rect.matrix[2].abs() < 1e-9 =>
            {
                as_line(rect.x, rect.y, rect.w, rect.h)
            }
            _ => None,
        })
        .collect()
}

fn stored_lines(sheet: &bir_sheet::SheetData) -> (usize, Vec<Line>) {
    let pages: Vec<_> = sheet.papers.iter().flat_map(|paper| &paper.pages).collect();
    let lines = pages
        .iter()
        .flat_map(|page| &page.rules)
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) if ink(&rect.fill) => as_line(rect.x, rect.y, rect.w, rect.h),
            _ => None,
        })
        .collect();
    (pages.len(), lines)
}

fn overlap(a: &Line, b: &Line) -> f64 {
    (a.x + a.w).min(b.x + b.w) - a.x.max(b.x)
}

/// Close pairs of parallel horizontal lines (gap under 2 pt) as the official
/// pages draw them: (upper weight, lower weight, gap) in hundredths/tenths.
fn close_pairs(lines: &[Line]) -> BTreeSet<(i64, i64, i64)> {
    let mut across: Vec<&Line> = lines.iter().filter(|l| l.across() && l.w > 20.0).collect();
    across.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut pairs = BTreeSet::new();
    for (index, a) in across.iter().enumerate() {
        for b in &across[index + 1..] {
            if b.y - a.y > 6.0 {
                break;
            }
            let gap = b.y - (a.y + a.h);
            if overlap(a, b) > 0.5 * a.w.min(b.w) && 0.05 < gap && gap < 2.0 {
                pairs.insert(pair_key(a, b, gap));
            }
        }
    }
    pairs
}

fn pair_key(a: &Line, b: &Line, gap: f64) -> (i64, i64, i64) {
    (
        (a.h * 100.0).round() as i64,
        (b.h * 100.0).round() as i64,
        (gap * 10.0).round() as i64,
    )
}

/// What the form's own pages draw.
struct Official {
    pages: usize,
    lines: Vec<Line>,
    pairs: BTreeSet<(i64, i64, i64)>,
    corners: BTreeSet<(i64, i64)>,
}

fn corner_key(side_weight: f64, line_weight: f64) -> (i64, i64) {
    (
        (side_weight * 100.0).round() as i64,
        (line_weight * 100.0).round() as i64,
    )
}

/// (side weight, line weight) of every corner where a frame-weight side of
/// the form's own pages ends on a horizontal line.
fn frame_corners(lines: &[Line]) -> BTreeSet<(i64, i64)> {
    let mut corners = BTreeSet::new();
    for side in lines
        .iter()
        .filter(|l| !l.across() && l.w >= FRAME_WEIGHT && l.h > 20.0)
    {
        for end in [side.y, side.y + side.h] {
            for line in lines.iter().filter(|l| l.across()) {
                if line.x <= side.x + side.w + 0.05
                    && line.x + line.w >= side.x - 0.05
                    && line.y <= end + 0.5
                    && line.y + line.h >= end - 0.5
                {
                    corners.insert(corner_key(side.w, line.h));
                }
            }
        }
    }
    corners
}

#[derive(Default)]
struct Faults {
    counts: BTreeMap<(&'static str, String), usize>,
    examples: Vec<String>,
}

impl Faults {
    fn add(&mut self, rule: &'static str, form: &str, example: String) {
        *self.counts.entry((rule, form.to_string())).or_default() += 1;
        if self.examples.len() < 24 {
            self.examples.push(format!("{rule} {example}"));
        }
    }
}

fn check_page(
    name: &str,
    page: usize,
    form: &str,
    lines: &[Line],
    official: &Official,
    faults: &mut Faults,
) {
    let (stored, pairs, corners) = (&official.lines, &official.pairs, &official.corners);
    let across: Vec<&Line> = lines.iter().filter(|l| l.across()).collect();
    let uprights: Vec<&Line> = lines.iter().filter(|l| !l.across()).collect();
    let has_side = |x: f64, y0: f64, y1: f64| {
        uprights
            .iter()
            .any(|v| (v.x + v.w / 2.0 - x).abs() < 1.5 && v.y <= y1 + 0.5 && v.y + v.h >= y0 - 0.5)
    };
    // R-D1: a frame line's ends meet its sides ...
    for line in across.iter().filter(|l| l.h >= FRAME_WEIGHT && l.w > 200.0) {
        for x in [line.x, line.x + line.w] {
            if !has_side(x, line.y, line.y + line.h) {
                faults.add(
                    "R-D1 open end",
                    form,
                    format!("{name} p{page} x {x:.2} y {:.2}", line.y),
                );
            }
        }
    }
    // ... and a frame side's ends meet a line at its own weight.
    for side in uprights
        .iter()
        .filter(|v| v.w >= FRAME_WEIGHT && v.h > 20.0)
    {
        for end in [side.y, side.y + side.h] {
            // A side carried on by another upright has no end here.
            let carried_on = lines.iter().any(|other| {
                !std::ptr::eq(other, *side)
                    && (other.x - side.x).abs() < 0.3
                    && other.w <= side.w + 0.05
                    && if end > side.y {
                        other.y <= end + 0.05 && other.y + other.h > end + 0.3
                    } else {
                        other.y < end - 0.3 && other.y + other.h >= end - 0.05
                    }
            });
            if carried_on {
                continue;
            }
            let closed = across.iter().any(|line| {
                let weight_kept =
                    line.h >= side.w - 0.01 || corners.contains(&corner_key(side.w, line.h));
                weight_kept
                    && line.x <= side.x + side.w + 0.05
                    && line.x + line.w >= side.x - 0.05
                    && line.y <= end + 0.5
                    && line.y + line.h >= end - 0.5
            });

            if !closed {
                faults.add(
                    "R-D1 unclosed side",
                    form,
                    format!("{name} p{page} x {:.2} y {end:.2}", side.x),
                );
            }
        }
    }
    // R-D2: a line is as heavy as the form draws it at its place.
    for line in &across {
        let weights: BTreeSet<i64> = stored
            .iter()
            .filter(|s| s.across() && (s.x - line.x).abs() < 0.06 && (s.w - line.w).abs() < 0.06)
            .map(|s| (s.h * 1000.0).round() as i64)
            .collect();
        let own = (line.h * 1000.0).round() as i64;
        if let Some(&heaviest) = weights.iter().next_back()
            && !weights.contains(&own)
            && heaviest > own + 5
        {
            faults.add(
                "R-D2 cut line",
                form,
                format!(
                    "{name} p{page} x {:.2} y {:.2} w {:.2} weight {:.3}",
                    line.x, line.y, line.w, line.h
                ),
            );
        }
    }
    // R-D3: two parallel lines closer than the form draws any such pair.
    let mut long: Vec<&&Line> = across.iter().filter(|l| l.w > 20.0).collect();
    long.sort_by(|a, b| a.y.total_cmp(&b.y));
    for (index, a) in long.iter().enumerate() {
        for b in &long[index + 1..] {
            if b.y - a.y > 6.0 {
                break;
            }
            let gap = b.y - (a.y + a.h);
            if overlap(a, b) > 0.5 * a.w.min(b.w)
                && 0.05 < gap
                && gap < 2.0
                && !pairs.contains(&pair_key(a, b, gap))
            {
                faults.add(
                    "R-D3 doubled boundary",
                    form,
                    format!("{name} p{page} y {:.2} and {:.2} gap {gap:.2}", a.y, b.y),
                );
            }
        }
    }
    // R-D4: nothing just under a frame's bottom, outside its table.
    for line in &across {
        for frame in across
            .iter()
            .filter(|f| f.h >= FRAME_WEIGHT && f.w >= 200.0)
        {
            if std::ptr::eq(*frame, *line) {
                continue;
            }
            let gap = line.y - (frame.y + frame.h);
            let reached = uprights.iter().any(|v| {
                v.y + v.h > frame.y + frame.h + 0.3
                    && v.y <= line.y + line.h
                    && frame.x - 1.0 <= v.x
                    && v.x <= frame.x + frame.w + 1.0
            });
            if (0.0..3.0).contains(&gap) && overlap(line, frame) > 0.5 * line.w && !reached {
                faults.add(
                    "R-D4 under frame",
                    form,
                    format!("{name} p{page} y {:.2} under {:.2}", line.y, frame.y),
                );
                break;
            }
        }
    }
}

#[test]
fn continuation_pages_keep_the_forms_frames() {
    let mut faults = Faults::default();
    let mut cache: BTreeMap<String, Official> = BTreeMap::new();
    let (mut samples, mut continuation_pages) = (0, 0);
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = bir_sheet::embedded_sheet(sample.slug).expect("sheet");
        let official = cache.entry(sample.slug.to_string()).or_insert_with(|| {
            let (pages, lines) = stored_lines(&sheet);
            Official {
                pages,
                pairs: close_pairs(&lines),
                corners: frame_corners(&lines),
                lines,
            }
        });
        let filled = bir_sheet::fill_sheet(&sheet, &sample.fields).expect("fill");
        let pages = bir_sheet::layout(&filled).expect("layout");
        if pages.len() <= official.pages {
            continue;
        }
        samples += 1;
        for (index, page) in pages.iter().enumerate().skip(official.pages) {
            continuation_pages += 1;
            let name = format!("{}/{}", sample.slug, sample.sample);
            check_page(
                &name,
                index + 1,
                sample.slug,
                &page_lines(&page.ops),
                official,
                &mut faults,
            );
        }
    }
    assert_eq!(
        (samples, continuation_pages),
        (25, 27),
        "samples and continuation pages checked"
    );
    assert!(
        faults.counts.is_empty(),
        "continuation frame faults by rule and form: {:?}\n{}",
        faults.counts,
        faults.examples.join("\n")
    );
}
