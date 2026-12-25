//! Repeatable page-bounds proof for the print path.
//!
//! This is test-only support for the ignored checker behind
//! `cargo test -p bir-print print_pdf_text_lines_stay_within_page_bounds -- --ignored --nocapture`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use lopdf::content::Content;
use lopdf::{Document, Object};
use serde_json::Value;

use crate::continuation::{discover_schedules, page_prints_registry_rows, POPUP_SCHEDULES};
use crate::{frozen_html, print_html};

const EXTRA_ROWS: usize = 40;
const BOUNDS_TOLERANCE_PT: f64 = 0.75;

fn checkout_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn form_slugs() -> Vec<String> {
    let root = checkout_root().join("html-frozen");
    let mut slugs: Vec<String> = std::fs::read_dir(root)
        .expect("html-frozen")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().join("writer-cells.json").exists())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    slugs.sort();
    if let Ok(filter) = bir_core::test_env::var("BIR_PRINT_PROOF_SLUGS") {
        let wanted: Vec<&str> = filter.split(',').map(str::trim).collect();
        slugs.retain(|slug| wanted.iter().any(|one| *one == slug));
    }
    slugs
}

struct ExpectedRow {
    heading: String,
    row_number: usize,
    values: Vec<String>,
}

fn proof_text_marker(schedule_index: usize, row_num: usize, column_index: usize) -> String {
    let prefix = (b'A' + schedule_index.min(25) as u8) as char;
    format!("{prefix}{row_num:02X}{column_index:X}")
}

fn proof_fields(slug: &str) -> Option<(BTreeMap<String, String>, Vec<ExpectedRow>)> {
    let parsed: Value = serde_json::from_str(frozen_html::writer_cells_json(slug)?).ok()?;
    let specs = discover_schedules(&parsed);
    let popup_defs: Vec<_> = POPUP_SCHEDULES
        .iter()
        .filter(|def| def.slug == slug)
        .collect();
    if specs.is_empty() && popup_defs.is_empty() {
        return None;
    }

    let mut fields = BTreeMap::new();
    let mut expected_rows = Vec::new();
    fields.insert("derived:tin".to_string(), "00012345300000".to_string());

    // Fill the official rows as well as EXTRA_ROWS rows beyond each schedule's
    // printed capacity. The values are invented; the proof only cares where the
    // print path lays the rows out.
    for (schedule_index, spec) in specs.iter().enumerate() {
        if popup_defs
            .iter()
            .any(|def| def.heading.eq_ignore_ascii_case(&spec.heading))
        {
            continue;
        }
        let min_idx = spec
            .columns
            .iter()
            .map(|col| col.start_idx)
            .min()
            .unwrap_or(1);
        let max_idx = spec
            .columns
            .iter()
            .map(|col| col.end_idx)
            .max()
            .unwrap_or(1);
        for raw_idx in min_idx..=(max_idx + EXTRA_ROWS) {
            let row_num = if min_idx == 0 { raw_idx + 1 } else { raw_idx };
            let mut expected_values = Vec::new();
            for (column_index, col) in spec.columns.iter().enumerate() {
                if raw_idx <= max_idx && (raw_idx < col.start_idx || raw_idx > col.end_idx) {
                    continue;
                }
                let heading = col.heading.to_ascii_lowercase();
                let value = if col.is_amount {
                    format!(
                        "{}.00",
                        10_000 + schedule_index * 1_000 + row_num * 17 + column_index
                    )
                } else if heading.contains("date") {
                    format!("01/{:02}/2026", ((row_num + column_index) % 28) + 1)
                } else if heading.contains("month") {
                    format!("{:02}/2026", ((row_num + column_index) % 12) + 1)
                } else if heading.contains("rate") || heading.contains("percent") {
                    format!("{}", 10 + ((row_num * 7 + column_index) % 80))
                } else if heading.contains("area") {
                    format!("{}", 100 + ((row_num * 7 + column_index) % 900))
                } else {
                    proof_text_marker(schedule_index, row_num, column_index)
                };
                if raw_idx > max_idx && !value.trim().is_empty() {
                    expected_values.push(value.clone());
                }
                fields.insert(format!("{}{raw_idx}", col.stem), value);
            }
            if raw_idx > max_idx && !expected_values.is_empty() {
                expected_rows.push(ExpectedRow {
                    heading: spec.heading.clone(),
                    row_number: row_num,
                    values: expected_values,
                });
            }
        }
    }

    // Where the page prints a registry entry's first rows itself (2200M,
    // 2200P, 2200S), the extra rows are the ones past them.
    for (popup_index, def) in popup_defs.iter().enumerate() {
        let first = if page_prints_registry_rows(slug) {
            def.printed_capacity - def.row_num_base + 1
        } else {
            1
        };
        for n in first..first + EXTRA_ROWS {
            let row_num = def.row_num_base + n;
            let mut expected_values = Vec::new();
            for (column_index, col) in def.columns.iter().enumerate() {
                let heading = col.heading.to_ascii_lowercase();
                let value = if col.is_amount {
                    format!(
                        "{}.00",
                        50_000 + popup_index * 1_000 + row_num * 19 + column_index
                    )
                } else if heading.contains("date") {
                    format!("02/{:02}/2026", ((row_num + column_index) % 28) + 1)
                } else if heading.contains("month") {
                    format!("{:02}/2026", ((row_num + column_index) % 12) + 1)
                } else if heading.contains("rate") || heading.contains("percent") {
                    format!("{}", 10 + ((row_num * 7 + column_index) % 80))
                } else if heading.contains("area") {
                    format!("{}", 100 + ((row_num * 7 + column_index) % 900))
                } else {
                    proof_text_marker(16 + popup_index, row_num, column_index)
                };
                // Two entries may share a box (2200P's ATC heads both of its
                // Others tables); the box keeps its first value and both
                // tables print it.
                let value = fields
                    .entry(col.key_template.replace("{n}", &n.to_string()))
                    .or_insert(value)
                    .clone();
                if !value.trim().is_empty() {
                    expected_values.push(value);
                }
            }
            if !expected_values.is_empty() {
                expected_rows.push(ExpectedRow {
                    heading: def.heading.to_string(),
                    row_number: row_num,
                    values: expected_values,
                });
            }
        }
    }

    Some((fields, expected_rows))
}

fn find_browser() -> Option<PathBuf> {
    if let Some(path) = bir_core::test_env::var_os("BIR_PRINT_PROOF_BROWSER") {
        return Some(PathBuf::from(path));
    }
    #[cfg(target_os = "macos")]
    {
        let chrome = PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
        if chrome.exists() {
            return Some(chrome);
        }
    }
    for name in [
        "google-chrome",
        "chrome",
        "chromium",
        "chromium-browser",
        "msedge",
    ] {
        if Command::new(name).arg("--version").output().is_ok() {
            return Some(PathBuf::from(name));
        }
    }
    None
}

fn browser_executable() -> PathBuf {
    find_browser().unwrap_or_else(|| {
        panic!(
            "the ignored page-bounds proof needs a Chromium browser; set BIR_PRINT_PROOF_BROWSER \
             to a Chrome, Chromium, or Edge executable"
        )
    })
}

fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace(' ', "%20");
    format!("file://{text}")
}

fn print_html_to_pdf(browser: &Path, html_path: &Path, pdf_path: &Path, profile_dir: &Path) {
    let mut child = Command::new(browser)
        .arg("--headless")
        .arg("--disable-gpu")
        .arg("--no-pdf-header-footer")
        .arg("--timeout=10000")
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg(format!("--print-to-pdf={}", pdf_path.display()))
        .arg(file_url(html_path))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|err| panic!("failed to start {}: {err}", browser.display()));

    // Newer Chromium releases sometimes leave the headless browser process
    // alive after writing the PDF. Treat a complete, stable output file as the
    // print boundary and terminate that browser instance. `spawn` (rather than
    // `output`) is deliberate: Chromium helper daemons can otherwise inherit the
    // captured pipes and keep the test blocked after printing.
    let mut exited = None;
    let mut stable_size = None;
    let mut stable_for = 0usize;
    for _ in 0..600 {
        if let Ok(Some(status)) = child.try_wait() {
            exited = Some(status);
            break;
        }
        let size = pdf_path.metadata().ok().map(|metadata| metadata.len());
        if stable_size == size && size.unwrap_or(0) > 0 {
            stable_for += 1;
            if stable_for >= 10 {
                let _ = child.kill();
                let _ = child.wait();
                exited = None;
                break;
            }
        } else {
            stable_for = 0;
        }
        stable_size = size;
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if exited.is_none() && child.try_wait().ok().flatten().is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }

    assert!(
        pdf_path
            .metadata()
            .map(|metadata| metadata.len())
            .unwrap_or(0)
            > 0,
        "browser PDF print failed: exit {:?}, missing or empty {}",
        exited,
        pdf_path.display()
    );
}

#[derive(Debug, Clone, Copy)]
struct Matrix {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Matrix {
    fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    fn translation(x: f64, y: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: x,
            f: y,
        }
    }

    /// Matrix product `self × other`: apply `other` to the local point first,
    /// then `self`.
    fn concat(self, other: Matrix) -> Matrix {
        Matrix {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }

    fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    fn from_operands(operands: &[Object]) -> Option<Self> {
        if operands.len() != 6 {
            return None;
        }
        Some(Self {
            a: number(&operands[0])?,
            b: number(&operands[1])?,
            c: number(&operands[2])?,
            d: number(&operands[3])?,
            e: number(&operands[4])?,
            f: number(&operands[5])?,
        })
    }
}

fn number(object: &Object) -> Option<f64> {
    object.as_float().ok().map(f64::from)
}

#[derive(Default)]
struct FontWidths {
    ranges: Vec<(u32, u32, f64)>,
    individual: HashMap<u32, f64>,
    default_width: f64,
}

impl FontWidths {
    fn width(&self, code: u32) -> f64 {
        if let Some(width) = self.individual.get(&code) {
            return *width;
        }
        for (start, end, width) in &self.ranges {
            if code >= *start && code <= *end {
                return *width;
            }
        }
        if self.default_width == 0.0 {
            500.0
        } else {
            self.default_width
        }
    }
}

struct FontMetrics {
    widths: FontWidths,
    two_byte: bool,
    to_unicode: BTreeMap<u32, String>,
}

fn dereference<'a>(doc: &'a Document, object: &'a Object) -> Option<&'a Object> {
    doc.dereference(object).ok().map(|(_, object)| object)
}

fn parse_w_array(array: &[Object]) -> FontWidths {
    let mut widths = FontWidths::default();
    let mut index = 0;
    while index + 1 < array.len() {
        let Some(start) = number(&array[index]).map(|n| n as u32) else {
            break;
        };
        match &array[index + 1] {
            Object::Array(values) => {
                for (offset, value) in values.iter().enumerate() {
                    if let Some(width) = number(value) {
                        widths.individual.insert(start + offset as u32, width);
                    }
                }
                index += 2;
            }
            Object::Integer(_) | Object::Real(_) => {
                if index + 2 >= array.len() {
                    break;
                }
                let Some(end) = number(&array[index + 1]).map(|n| n as u32) else {
                    break;
                };
                let Some(width) = number(&array[index + 2]) else {
                    break;
                };
                // Width ranges in these PDFs are sparse and small. Avoid turning a
                // malformed huge range into an allocation or a long loop.
                if end >= start && end - start < 4096 {
                    widths.ranges.push((start, end, width));
                }
                index += 3;
            }
            _ => break,
        }
    }
    widths
}

fn width_source<'a>(doc: &'a Document, object: &'a Object) -> Option<&'a lopdf::Dictionary> {
    dereference(doc, object)?.as_dict().ok()
}

fn font_metrics(doc: &Document, font: &lopdf::Dictionary) -> FontMetrics {
    let two_byte = font
        .get(b"Subtype")
        .and_then(Object::as_name_str)
        .map(|subtype| subtype == "Type0")
        .unwrap_or(false)
        || font
            .get(b"Encoding")
            .and_then(Object::as_name_str)
            .map(|encoding| encoding.starts_with("Identity"))
            .unwrap_or(false);

    let mut source = None;
    if let Ok(descendants_object) = font.get(b"DescendantFonts") {
        if let Some(Object::Array(descendants)) = dereference(doc, descendants_object) {
            if let Some(first) = descendants.first() {
                source = width_source(doc, first);
            }
        }
    }
    let source = source.unwrap_or(font);

    let mut widths = font
        .get(b"W")
        .ok()
        .and_then(|object| dereference(doc, object))
        .and_then(|object| object.as_array().ok())
        .map(|array| parse_w_array(array))
        .unwrap_or_default();
    if widths.individual.is_empty() && widths.ranges.is_empty() {
        if let Some(object) = source
            .get(b"W")
            .ok()
            .and_then(|object| dereference(doc, object))
        {
            if let Ok(array) = object.as_array() {
                widths = parse_w_array(array);
            }
        }
    }
    if widths.individual.is_empty() && widths.ranges.is_empty() {
        // Simple fonts carry FirstChar plus Widths rather than the CID-keyed W array.
        let first_char = source
            .get(b"FirstChar")
            .and_then(Object::as_float)
            .unwrap_or(0.0) as u32;
        if let Some(object) = source
            .get(b"Widths")
            .ok()
            .and_then(|object| dereference(doc, object))
        {
            if let Ok(array) = object.as_array() {
                for (offset, value) in array.iter().enumerate() {
                    if let Some(width) = number(value) {
                        widths.individual.insert(first_char + offset as u32, width);
                    }
                }
            }
        }
    }
    widths.default_width = source
        .get(b"DW")
        .and_then(Object::as_float)
        .map(f64::from)
        .unwrap_or(500.0);
    let to_unicode = font
        .get(b"ToUnicode")
        .ok()
        .and_then(|object| dereference(doc, object))
        .and_then(|object| object.as_stream().ok())
        .and_then(|stream| stream.get_plain_content().ok())
        .map(|content| parse_to_unicode_cmap(&content))
        .unwrap_or_default();

    FontMetrics {
        widths,
        two_byte,
        to_unicode,
    }
}

fn hex_tokens(line: &str) -> Vec<Vec<u8>> {
    let mut tokens = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('>') else {
            break;
        };
        let hex: String = after[..end]
            .chars()
            .filter(|ch| ch.is_ascii_hexdigit())
            .collect();
        if hex.len() >= 2 {
            let mut bytes = Vec::new();
            let mut index = 0;
            while index + 1 < hex.len() {
                if let Ok(byte) = u8::from_str_radix(&hex[index..index + 2], 16) {
                    bytes.push(byte);
                }
                index += 2;
            }
            tokens.push(bytes);
        }
        rest = &after[end + 1..];
    }
    tokens
}

fn utf16_hex(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_be_bytes([chunk[0], chunk[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn cid(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || bytes.len() > 4 {
        return None;
    }
    let mut value = 0u32;
    for byte in bytes {
        value = (value << 8) | u32::from(*byte);
    }
    Some(value)
}

/// The Unicode map Chromium embeds beside subset fonts. Without it a Type0
/// font's two-byte glyph ids decode as noise and the proof cannot know which
/// continuation row reached the PDF.
fn parse_to_unicode_cmap(content: &[u8]) -> BTreeMap<u32, String> {
    let text = String::from_utf8_lossy(content);
    let mut map = BTreeMap::new();
    let mut in_char = false;
    let mut in_range = false;
    for line in text.lines() {
        if line.contains("beginbfchar") {
            in_char = true;
            continue;
        }
        if line.contains("endbfchar") {
            in_char = false;
            continue;
        }
        if line.contains("beginbfrange") {
            in_range = true;
            continue;
        }
        if line.contains("endbfrange") {
            in_range = false;
            continue;
        }
        let tokens = hex_tokens(line);
        if in_char && tokens.len() >= 2 {
            if let Some(source) = cid(&tokens[0]) {
                map.insert(source, utf16_hex(&tokens[1]));
            }
        } else if in_range && tokens.len() >= 3 {
            let (Some(start), Some(end)) = (cid(&tokens[0]), cid(&tokens[1])) else {
                continue;
            };
            if end < start || end - start > 4096 {
                continue;
            }
            if line.contains('[') {
                for (offset, destination) in tokens
                    .iter()
                    .skip(2)
                    .enumerate()
                    .take((end - start + 1) as usize)
                {
                    map.insert(start + offset as u32, utf16_hex(destination));
                }
            } else if let Some(destination) = cid(&tokens[2]) {
                for source in start..=end {
                    let width = tokens[2].len().max(2);
                    let encoded = (destination + source - start).to_be_bytes();
                    map.insert(
                        source,
                        utf16_hex(&encoded[encoded.len().saturating_sub(width)..]),
                    );
                }
            }
        }
    }
    map
}

fn decode_cid_text(bytes: &[u8], map: &BTreeMap<u32, String>) -> String {
    let one_byte = map.keys().all(|code| *code <= 0xff)
        && !(bytes.len() % 2 == 0
            && !bytes.is_empty()
            && bytes.iter().step_by(2).all(|byte| *byte == 0));
    if one_byte {
        return bytes
            .iter()
            .map(|byte| {
                let code = u32::from(*byte);
                map.get(&code)
                    .cloned()
                    .unwrap_or_else(|| char::from_u32(code).unwrap_or('\u{fffd}').to_string())
            })
            .collect();
    }
    let mut out = String::new();
    for chunk in bytes.chunks_exact(2) {
        let code = u32::from(u16::from_be_bytes([chunk[0], chunk[1]]));
        if let Some(text) = map.get(&code) {
            out.push_str(text);
        } else if let Some(ch) = char::from_u32(code) {
            out.push(ch);
        }
    }
    out
}

fn string_codes(bytes: &[u8], two_byte: bool) -> Vec<u32> {
    if two_byte {
        bytes
            .chunks_exact(2)
            .map(|pair| u32::from(u16::from_be_bytes([pair[0], pair[1]])))
            .collect()
    } else {
        bytes.iter().map(|byte| u32::from(*byte)).collect()
    }
}

fn utf16_lossy_hex(bytes: &[u8], two_byte: bool) -> String {
    if two_byte {
        let codes: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&codes)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn text_width(bytes: &[u8], metrics: &FontMetrics, font_size: f64, char_spacing: f64) -> f64 {
    let codes = string_codes(bytes, metrics.two_byte);
    let glyph_width: f64 = codes
        .iter()
        .map(|code| metrics.widths.width(*code) / 1000.0 * font_size)
        .sum();
    glyph_width + char_spacing * codes.len() as f64
}

#[derive(Debug)]
struct TextBounds {
    page: u32,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    width: f64,
    height: f64,
    text: String,
}

#[derive(Clone)]
struct TextState {
    matrix: Matrix,
    line_matrix: Matrix,
    font: Vec<u8>,
    font_size: f64,
    leading: f64,
    char_spacing: f64,
    word_spacing: f64,
    horizontal_scaling: f64,
}

impl TextState {
    fn new() -> Self {
        Self {
            matrix: Matrix::identity(),
            line_matrix: Matrix::identity(),
            font: Vec::new(),
            font_size: 0.0,
            leading: 0.0,
            char_spacing: 0.0,
            word_spacing: 0.0,
            horizontal_scaling: 100.0,
        }
    }
}

fn operand_string<'a>(object: &'a Object) -> Option<&'a [u8]> {
    object.as_str().ok()
}

fn show_text(
    bytes: &[u8],
    state: &mut TextState,
    ctm: Matrix,
    metrics: &FontMetrics,
    page: u32,
    out: &mut Vec<TextBounds>,
) {
    if bytes.is_empty() || state.font_size == 0.0 {
        return;
    }
    let advance = text_width(bytes, metrics, state.font_size, state.char_spacing)
        * state.horizontal_scaling
        / 100.0;
    let rendering = ctm.concat(state.matrix);
    let low = -0.25 * state.font_size;
    let high = 0.85 * state.font_size;
    let corners = [
        rendering.apply(0.0, low),
        rendering.apply(advance, low),
        rendering.apply(0.0, high),
        rendering.apply(advance, high),
    ];
    let x0 = corners
        .iter()
        .map(|point| point.0)
        .fold(f64::INFINITY, f64::min);
    let x1 = corners
        .iter()
        .map(|point| point.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let y0 = corners
        .iter()
        .map(|point| point.1)
        .fold(f64::INFINITY, f64::min);
    let y1 = corners
        .iter()
        .map(|point| point.1)
        .fold(f64::NEG_INFINITY, f64::max);
    out.push(TextBounds {
        page,
        x0,
        y0,
        x1,
        y1,
        width: advance,
        height: high - low,
        text: if metrics.to_unicode.is_empty() {
            utf16_lossy_hex(bytes, metrics.two_byte)
        } else {
            decode_cid_text(bytes, &metrics.to_unicode)
        },
    });
    state.matrix = state.matrix.concat(Matrix::translation(advance, 0.0));
}

fn show_array(
    array: &[Object],
    state: &mut TextState,
    ctm: Matrix,
    metrics: &FontMetrics,
    page: u32,
    out: &mut Vec<TextBounds>,
) {
    // TJ numbers are thousandths of text size subtracted from the advance.
    // Each number moves where the NEXT string starts, so a string is placed
    // after the adjustments that come before it in the array — not as one run
    // with the summed adjustment applied afterwards.
    let mut adjustment = 0.0;
    for object in array {
        if let Some(bytes) = operand_string(object) {
            if adjustment != 0.0 {
                state.matrix = state.matrix.concat(Matrix::translation(adjustment, 0.0));
                adjustment = 0.0;
            }
            show_text(bytes, state, ctm, metrics, page, out);
        } else if let Some(n) = number(object) {
            adjustment -= n / 1000.0 * state.font_size;
        }
    }
    // Trailing adjustments still move the text position: an array with no
    // string (`[-500] TJ`) advances like any other positioning operation.
    if adjustment != 0.0 {
        state.matrix = state.matrix.concat(Matrix::translation(adjustment, 0.0));
    }
}

fn move_text_line(state: &mut TextState, x: f64, y: f64) {
    state.line_matrix = state.line_matrix.concat(Matrix::translation(x, y));
    state.matrix = state.line_matrix;
}

fn resolved_dict<'a>(doc: &'a Document, object: &'a Object) -> Option<&'a lopdf::Dictionary> {
    dereference(doc, object)?.as_dict().ok()
}

fn stream_matrix(stream: &lopdf::Stream) -> Matrix {
    stream
        .dict
        .get(b"Matrix")
        .ok()
        .and_then(|object| object.as_array().ok())
        .and_then(|array| Matrix::from_operands(array))
        .unwrap_or_else(Matrix::identity)
}

fn font_map(doc: &Document, resources: &lopdf::Dictionary) -> HashMap<Vec<u8>, FontMetrics> {
    let mut fonts = HashMap::new();
    if let Some(object) = resources
        .get(b"Font")
        .ok()
        .and_then(|object| dereference(doc, object))
    {
        if let Ok(entries) = object.as_dict() {
            for (name, object) in entries.iter() {
                if let Some(font) =
                    dereference(doc, object).and_then(|object| object.as_dict().ok())
                {
                    fonts.insert(name.clone(), font_metrics(doc, font));
                }
            }
        }
    }
    fonts
}

fn child_resources<'a>(
    doc: &'a Document,
    stream: &'a lopdf::Stream,
    inherited: &'a lopdf::Dictionary,
) -> &'a lopdf::Dictionary {
    stream
        .dict
        .get(b"Resources")
        .ok()
        .and_then(|object| resolved_dict(doc, object))
        .unwrap_or(inherited)
}

fn process_content_stream(
    doc: &Document,
    data: &[u8],
    resources: &lopdf::Dictionary,
    initial_ctm: Matrix,
    page: u32,
    out: &mut Vec<TextBounds>,
    depth: usize,
) {
    if depth > 8 {
        return;
    }
    let Ok(content) = Content::decode(data) else {
        return;
    };
    let fonts = font_map(doc, resources);
    let fallback = FontMetrics {
        widths: FontWidths::default(),
        two_byte: true,
        to_unicode: BTreeMap::new(),
    };
    let mut ctm = initial_ctm;
    let mut graphics_stack = Vec::new();
    let mut text = TextState::new();

    for operation in &content.operations {
        match operation.operator.as_str() {
            "q" => graphics_stack.push((ctm, text.clone())),
            "Q" => {
                if let Some((saved_ctm, saved_text)) = graphics_stack.pop() {
                    ctm = saved_ctm;
                    text = saved_text;
                }
            }
            "cm" => {
                if let Some(matrix) = Matrix::from_operands(&operation.operands) {
                    ctm = ctm.concat(matrix);
                }
            }
            "BT" => text = TextState::new(),
            "Tf" => {
                if let Some(name) = operation
                    .operands
                    .first()
                    .and_then(|object| object.as_name().ok())
                {
                    text.font = name.to_vec();
                }
                if let Some(size) = operation.operands.get(1).and_then(number) {
                    text.font_size = size;
                }
            }
            "Tc" => {
                text.char_spacing = operation
                    .operands
                    .first()
                    .and_then(number)
                    .unwrap_or(text.char_spacing)
            }
            "Tw" => {
                text.word_spacing = operation
                    .operands
                    .first()
                    .and_then(number)
                    .unwrap_or(text.word_spacing)
            }
            "Tz" => {
                text.horizontal_scaling = operation
                    .operands
                    .first()
                    .and_then(number)
                    .unwrap_or(text.horizontal_scaling)
            }
            "TL" => {
                text.leading = operation
                    .operands
                    .first()
                    .and_then(number)
                    .unwrap_or(text.leading)
            }
            "Tm" => {
                if let Some(matrix) = Matrix::from_operands(&operation.operands) {
                    text.matrix = matrix;
                    text.line_matrix = matrix;
                }
            }
            "Td" => {
                if operation.operands.len() == 2 {
                    let x = number(&operation.operands[0]).unwrap_or(0.0);
                    let y = number(&operation.operands[1]).unwrap_or(0.0);
                    move_text_line(&mut text, x, y);
                }
            }
            "TD" => {
                if operation.operands.len() == 2 {
                    let x = number(&operation.operands[0]).unwrap_or(0.0);
                    let y = number(&operation.operands[1]).unwrap_or(0.0);
                    text.leading = -y;
                    move_text_line(&mut text, x, y);
                }
            }
            "T*" => {
                let leading = text.leading;
                move_text_line(&mut text, 0.0, -leading);
            }
            "Tj" => {
                if let Some(bytes) = operation.operands.first().and_then(operand_string) {
                    let metrics = fonts.get(&text.font).unwrap_or(&fallback);
                    show_text(bytes, &mut text, ctm, metrics, page, out);
                }
            }
            "TJ" => {
                if let Some(Object::Array(array)) = operation.operands.first() {
                    let metrics = fonts.get(&text.font).unwrap_or(&fallback);
                    show_array(array, &mut text, ctm, metrics, page, out);
                }
            }
            "Do" => {
                let Some(name) = operation
                    .operands
                    .first()
                    .and_then(|object| object.as_name().ok())
                else {
                    continue;
                };
                let Some(xobjects) = resources
                    .get(b"XObject")
                    .ok()
                    .and_then(|object| dereference(doc, object))
                    .and_then(|object| object.as_dict().ok())
                else {
                    continue;
                };
                let Some(object) = xobjects.get(name).ok() else {
                    continue;
                };
                let Some(Object::Stream(stream)) = dereference(doc, object) else {
                    continue;
                };
                if stream
                    .dict
                    .get(b"Subtype")
                    .and_then(Object::as_name_str)
                    .unwrap_or("")
                    != "Form"
                {
                    continue;
                }
                let nested_resources = child_resources(doc, stream, resources);
                let nested_ctm = ctm.concat(stream_matrix(stream));
                if let Ok(nested_data) = stream.decompressed_content() {
                    process_content_stream(
                        doc,
                        &nested_data,
                        nested_resources,
                        nested_ctm,
                        page,
                        out,
                        depth + 1,
                    );
                }
            }
            _ => {}
        }
    }
}

fn extract_text_bounds_recursive(pdf_path: &Path) -> Vec<TextBounds> {
    let bytes = std::fs::read(pdf_path).expect("read proof PDF");
    let document = Document::load_mem(&bytes).expect("parse proof PDF");
    let mut out = Vec::new();
    for (page_number, page_id) in document.get_pages() {
        let page = document.get_dictionary(page_id).expect("page dictionary");
        let media_box = page
            .get(b"MediaBox")
            .and_then(Object::as_array)
            .expect("page MediaBox");
        let box_x1 = number(&media_box[2]).unwrap();
        let box_y1 = number(&media_box[3]).unwrap();
        let resources = page
            .get(b"Resources")
            .ok()
            .and_then(|object| resolved_dict(&document, object))
            .expect("page Resources");
        let data = document.get_page_content(page_id).expect("page content");
        let mut lines = Vec::new();
        process_content_stream(
            &document,
            &data,
            resources,
            Matrix::identity(),
            page_number,
            &mut lines,
            0,
        );
        for line in lines {
            out.push(TextBounds {
                width: box_x1,
                height: box_y1,
                ..line
            });
        }
    }
    out
}

fn compact_text(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

fn digits_only(text: &str) -> String {
    text.chars().filter(|ch| ch.is_ascii_digit()).collect()
}

fn whole_token_present(haystack: &str, needle: &str) -> bool {
    let chars: Vec<char> = needle.chars().collect();
    let text: Vec<char> = haystack.chars().collect();
    text.iter().enumerate().any(|(start, first)| {
        if Some(first) != chars.first() {
            return false;
        }
        if start > 0 && text[start - 1].is_ascii_alphanumeric() {
            return false;
        }
        let mut at = start + 1;
        for wanted in &chars[1..] {
            while at < text.len() && text[at].is_whitespace() {
                at += 1;
            }
            if at >= text.len() || text[at] != *wanted {
                return false;
            }
            at += 1;
        }
        at >= text.len() || !text[at].is_ascii_alphanumeric()
    })
}

fn significant_digits(text: &str) -> String {
    let mut text = text.trim().to_string();
    if let Some(dot) = text.find('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.len() == dot + 1 {
            text.pop();
        }
    }
    digits_only(&text)
}

fn pdf_has_value(pdf_text: &str, expected: &str) -> bool {
    let compact = compact_text(expected);
    if compact.is_empty() {
        return true;
    }
    if expected.chars().any(|ch| ch.is_ascii_alphabetic()) {
        return whole_token_present(pdf_text, &compact);
    }
    let digits = significant_digits(expected);
    !digits.is_empty() && digits_only(pdf_text).contains(&digits)
}

fn pdf_row_texts(lines: &[TextBounds]) -> Vec<String> {
    let mut ordered: Vec<&TextBounds> = lines.iter().collect();
    ordered.sort_by(|left, right| {
        let left_center = (left.y0 + left.y1) / 2.0;
        let right_center = (right.y0 + right.y1) / 2.0;
        (left.page, left_center, left.x0)
            .partial_cmp(&(right.page, right_center, right.x0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut rows = Vec::new();
    let mut row: Vec<&TextBounds> = Vec::new();
    let mut row_page = 0;
    let mut row_center = 0.0;
    for line in ordered {
        let center = (line.y0 + line.y1) / 2.0;
        if !row.is_empty() && (line.page != row_page || (center - row_center).abs() > 2.0) {
            row.sort_by(|left, right| {
                left.x0
                    .partial_cmp(&right.x0)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            rows.push(
                row.iter()
                    .map(|part| part.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            row.clear();
        }
        if row.is_empty() {
            row_page = line.page;
            row_center = center;
        }
        row.push(line);
    }
    if !row.is_empty() {
        row.sort_by(|left, right| {
            left.x0
                .partial_cmp(&right.x0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        rows.push(
            row.iter()
                .map(|part| part.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    rows
}

fn missing_in_own_pdf_row(row_texts: &[String], values: &[String]) -> Vec<String> {
    values
        .iter()
        .filter(|expected| {
            !row_texts.iter().any(|row_text| {
                pdf_has_value(row_text, expected)
                    && (values.len() == 1
                        || values
                            .iter()
                            .any(|other| other != *expected && pdf_has_value(row_text, other)))
            })
        })
        .cloned()
        .collect()
}

fn static_print_html(slug: &str, html: &str) -> String {
    let mut prepared = print_html::prepare_html(html);
    let override_path = checkout_root()
        .join("print-overrides")
        .join(format!("{slug}.css"));
    if let Ok(css) = std::fs::read_to_string(override_path) {
        prepared = print_html::inject_override(slug, &prepared, &css);
    }
    print_html::inject_print_css(&print_html::staticize(&prepared))
}

#[test]
// Proof checker for #658: print 40 extra rows per sheet, render a PDF with
// the same browser-print stylesheet the app applies, and check every PDF text
// line against its page box.
#[ignore]
fn print_pdf_text_lines_stay_within_page_bounds() {
    let browser = browser_executable();
    let directory = tempfile::tempdir().expect("proof tempdir");
    let mut failures = Vec::new();
    let mut missing_rows = Vec::new();
    let mut checked_forms = 0usize;
    let mut checked_lines = 0usize;

    for slug in form_slugs() {
        let Some((fields, expected_rows)) = proof_fields(&slug) else {
            continue;
        };
        checked_forms += 1;
        let document = frozen_html::filled_document_with_report(&slug, &fields, None)
            .unwrap_or_else(|err| panic!("{slug}: fill failed: {err}"));
        assert!(
            !document.overflow.is_empty(),
            "{slug}: the proof fill must overflow at least one schedule"
        );
        let html = static_print_html(&slug, &document.html);
        let html_path = directory.path().join(format!("{slug}.html"));
        let pdf_path = directory.path().join(format!("{slug}.pdf"));
        let profile_dir = directory.path().join(format!("{slug}-chrome"));
        std::fs::write(&html_path, html).expect("write proof HTML");
        print_html_to_pdf(&browser, &html_path, &pdf_path, &profile_dir);
        if let Some(keep_dir) = bir_core::test_env::var_os("BIR_PRINT_PROOF_KEEP") {
            // The variable names the directory the kept copies go into.
            let keep_dir = PathBuf::from(keep_dir);
            std::fs::create_dir_all(&keep_dir).unwrap_or_else(|err| {
                panic!(
                    "BIR_PRINT_PROOF_KEEP: cannot create {}: {err}",
                    keep_dir.display()
                )
            });
            for artifact in [&html_path, &pdf_path] {
                let target = keep_dir.join(artifact.file_name().expect("artifact file name"));
                std::fs::copy(artifact, &target).unwrap_or_else(|err| {
                    panic!(
                        "BIR_PRINT_PROOF_KEEP: cannot copy {} to {}: {err}",
                        artifact.display(),
                        target.display()
                    )
                });
            }
        }

        let lines = extract_text_bounds_recursive(&pdf_path);
        assert!(
            !lines.is_empty(),
            "{slug}: the proof PDF has no extractable text lines"
        );
        let row_texts = pdf_row_texts(&lines);
        for row in &expected_rows {
            let missing = missing_in_own_pdf_row(&row_texts, &row.values);
            if !missing.is_empty() {
                missing_rows.push(format!(
                    "{slug}: {} row {} missing PDF text {}",
                    row.heading,
                    row.row_number,
                    missing.join(", ")
                ));
            }
        }
        checked_lines += lines.len();
        for line in lines {
            if line.x0 < -BOUNDS_TOLERANCE_PT
                || line.y0 < -BOUNDS_TOLERANCE_PT
                || line.x1 > line.width + BOUNDS_TOLERANCE_PT
                || line.y1 > line.height + BOUNDS_TOLERANCE_PT
            {
                failures.push(format!(
                    "{slug} page {}: [{:.2},{:.2} .. {:.2},{:.2}] outside [0,0 .. {:.2},{:.2}] {:?}",
                    line.page, line.x0, line.y0, line.x1, line.y1, line.width, line.height, line.text
                ));
            }
        }
    }

    assert!(
        checked_forms > 0,
        "no forms with repeatable schedules were selected for the page-bounds proof"
    );
    println!(
        "page-bounds proof: {checked_forms} forms, {checked_lines} PDF text lines checked, {} bound failures, {} missing rows",
        failures.len(),
        missing_rows.len()
    );
    assert!(
        missing_rows.is_empty(),
        "filled continuation rows missing from the PDF ({} rows):\n  - {}",
        missing_rows.len(),
        missing_rows
            .iter()
            .take(80)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n  - ")
    );
    assert!(
        failures.is_empty(),
        "PDF text outside page bounds ({} failures):\n  - {}",
        failures.len(),
        failures
            .iter()
            .take(80)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n  - ")
    );
}
#[test]
fn expected_text_matches_whole_tokens_and_significant_digits() {
    assert!(whole_token_present("prefix P0R1C1 suffix", "P0R1C1"));
    assert!(!whole_token_present("P0R1C10", "P0R1C1"));
    assert!(whole_token_present("P 0 R 1 C 1", "P0R1C1"));
    assert_eq!(significant_digits("50,799.00"), "50799");
    assert_eq!(significant_digits("02/05/2026"), "02052026");
}

#[test]
fn expected_cells_must_match_in_their_own_pdf_row() {
    let line = |y0: f64, text: &str| TextBounds {
        page: 1,
        x0: 0.0,
        y0,
        x1: 10.0,
        y1: y0 + 6.0,
        width: 10.0,
        height: 6.0,
        text: text.to_string(),
    };
    let lines = vec![
        line(10.0, "P0R1C1"),
        line(10.0, "50,799.00"),
        line(20.0, "02/05/2026"),
    ];
    let rows = pdf_row_texts(&lines);
    assert_eq!(
        missing_in_own_pdf_row(
            &rows,
            &[
                "P0R1C1".to_string(),
                "50,799.00".to_string(),
                "02/05/2026".to_string(),
            ],
        ),
        vec!["02/05/2026".to_string()]
    );
}

#[test]
fn to_unicode_cmap_decodes_chars_and_bounded_ranges() {
    let cmap = br"3 beginbfchar
<0001> <0041>
endbfchar
1 beginbfrange
<0002> <0004> <0042>
endbfrange
1 beginbfrange
<0005> <5005> <0043>
endbfrange";
    let map = parse_to_unicode_cmap(cmap);
    assert_eq!(map.get(&1).map(String::as_str), Some("A"));
    assert_eq!(map.get(&2).map(String::as_str), Some("B"));
    assert_eq!(map.get(&4).map(String::as_str), Some("D"));
    assert!(!map.contains_key(&5), "an enormous range is capped");
    assert_eq!(decode_cid_text(&[0, 1, 0, 3], &map), "AC");
}

fn test_metrics() -> FontMetrics {
    FontMetrics {
        widths: FontWidths::default(),
        two_byte: false,
        to_unicode: BTreeMap::new(),
    }
}

#[test]
fn tj_array_places_each_string_after_the_adjustments_before_it() {
    // [(A) -5000 (B)] TJ at 10 pt: the -5000 adjustment is 50 pt of extra
    // advance, so B starts 50 pt right of where A ended — not in one run.
    let array = vec![
        Object::string_literal("A"),
        Object::Integer(-5000),
        Object::string_literal("B"),
    ];
    let mut state = TextState::new();
    state.font_size = 10.0;
    let metrics = test_metrics();
    let mut out = Vec::new();
    show_array(
        &array,
        &mut state,
        Matrix::identity(),
        &metrics,
        1,
        &mut out,
    );
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].text, "A");
    assert_eq!(out[1].text, "B");
    let gap = out[1].x0 - out[0].x1;
    assert!(
        (gap - 50.0).abs() < 0.001,
        "B must start 50 pt after A's end, got gap {gap}"
    );
}

#[test]
fn tj_array_of_only_numbers_still_advances() {
    // [-500] TJ at 10 pt has no string and must still move the text position
    // 5 pt right.
    let array = vec![Object::Integer(-500)];
    let mut state = TextState::new();
    state.font_size = 10.0;
    let metrics = test_metrics();
    let mut out = Vec::new();
    show_array(
        &array,
        &mut state,
        Matrix::identity(),
        &metrics,
        1,
        &mut out,
    );
    assert!(out.is_empty());
    assert!(
        (state.matrix.e - 5.0).abs() < 0.001,
        "the position must advance 5 pt, got {}",
        state.matrix.e
    );
}

/// Print bare continuation markup as its own document. The frozen sheet's
/// embedded font subset decodes as glyph noise, so text identity proves
/// nothing in these PDFs; positions are exact. The document is nothing but
/// the table under test plus the frozen sheet's base rule
/// `* { box-sizing:border-box }` (base.css), so the cells measure with the
/// same border-box geometry production prints with.
fn print_continuation_pdf(
    browser: &Path,
    continuation_html: &str,
    pdf_path: &Path,
    directory: &Path,
) {
    let html = format!(
        "<html><head><style>@page {{ size: 612pt 936pt; margin: 0; }}\n\
         * {{ box-sizing:border-box }}</style></head>\
         <body style=\"margin:0\">{continuation_html}</body></html>"
    );
    let html_path = directory.join("continuation-overlap.html");
    let profile_dir = directory.join("chrome");
    std::fs::write(&html_path, html).expect("write continuation overlap HTML");
    print_html_to_pdf(browser, &html_path, pdf_path, &profile_dir);
}

#[ignore = "needs headless Chromium; run with the page-bounds proof (issue #724)"]
#[test]
fn adjacent_long_amounts_do_not_overlap_in_the_wide_continuation_table() {
    // Run explicitly with:
    // cargo test -p bir-print -- --ignored adjacent_long_amounts_do_not_overlap_in_the_wide_continuation_table
    // #660 review: raising 2200M Schedule 1's continuation table to the 7.5 pt
    // floor made adjacent amount columns print over each other ("2,000,000.00"
    // next to "1,000,000.00" in row 11). Render exactly that row and assert no
    // two glyphs of the continuation print overlap horizontally beyond what
    // pair kerning explains: real kerning stays well under a fifth of the font
    // size, a column collision overlaps by whole digits.
    let browser = browser_executable();
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".to_string(), "00012345300000".to_string());
    fields.insert(
        "frm2200M:txtPg1Pt1I6RegisteredName".to_string(),
        "MINERAL PRODUCTS FILING CORPORATION".to_string(),
    );
    for (key, value) in [
        ("frm2200M:txtSched1_description11", "MINERAL"),
        ("frm2200M:txtSched1_PlaceOfRemoval11", "PROVINCE 11"),
        ("frm2200M:txtSched1_VOMRITaxableA11", "10000.00"),
        ("frm2200M:txtSched1_VOMRIExemptB11", "1000.00"),
        ("frm2200M:txtSched1_LocallyExtractedRateC11", "2.00"),
        ("frm2200M:txtSched1_LocallyExtractedRateD11", "3.00"),
        ("frm2200M:txtSched1_LocallyExtractedTaxRateE11", "4.00"),
        ("frm2200M:txtSched1_LocallyExtractedTaxDueF11", "500.00"),
        ("frm2200M:txtSched1_ImportedTaxableG11", "20000.00"),
        ("frm2200M:txtSched1_ImportedExemptH11", "2000.00"),
        ("frm2200M:txtSched1_ImportedTaxDue11", "2000000.00"),
        ("frm2200M:txtSched1_ImportedTaxRate11", "5.00"),
        ("frm2200M:txtSched1_TaxDueAdjustment11", "1000000.00"),
        ("frm2200M:txtSched1_TotalTaxDue11", "999999999.99"),
    ] {
        fields.insert(key.to_string(), value.to_string());
    }

    let report = crate::continuation::detect_overflow("2200m-2018", &fields)
        .expect("2200M overflow detection");
    let continuation_html = crate::continuation::continuation_pages_html(
        "2200m-2018",
        &fields,
        &report,
        "612pt",
        "936pt",
    );
    assert!(
        !continuation_html.is_empty(),
        "row 11 must overflow onto an additional sheet"
    );

    let directory = tempfile::tempdir().expect("overlap test tempdir");
    let pdf_path = directory.path().join("continuation-overlap.pdf");
    print_continuation_pdf(&browser, &continuation_html, &pdf_path, directory.path());

    let lines = extract_text_bounds_recursive(&pdf_path);
    assert!(
        !lines.is_empty(),
        "the continuation PDF has no extractable text"
    );

    // Group the glyphs of each page into text lines by vertical position, then
    // walk each line left to right. A glyph may reach back over the previous
    // glyph's advance box only by kerning, which stays small next to the font
    // size; anything larger is one column's text printed over another's.
    let mut worst_overlap = 0.0f64;
    let mut worst_desc = String::new();
    let mut pages: BTreeMap<u32, Vec<&TextBounds>> = BTreeMap::new();
    for line in &lines {
        pages.entry(line.page).or_default().push(line);
    }
    for (page, mut glyphs) in pages {
        glyphs.sort_by(|a, b| {
            a.y0.partial_cmp(&b.y0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut row: Vec<&TextBounds> = Vec::new();
        let mut rows: Vec<Vec<&TextBounds>> = Vec::new();
        for glyph in glyphs {
            if let Some(last) = row.last() {
                let same_line = glyph.y0 <= last.y1 && last.y0 <= glyph.y1;
                if !same_line {
                    rows.push(std::mem::take(&mut row));
                }
            }
            row.push(glyph);
        }
        if !row.is_empty() {
            rows.push(row);
        }
        for row in rows {
            let mut row = row;
            row.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
            for pair in row.windows(2) {
                let (left, right) = (pair[0], pair[1]);
                if !(left.y0 <= right.y1 && right.y0 <= left.y1) {
                    continue;
                }
                // Stacked lines of one wrapped cell start at the same x and
                // their tall extraction boxes overlap; they are not columns
                // printing over each other. Only glyphs sharing a baseline
                // can be the same printed line.
                let line_height = (left.y1 - left.y0).max(right.y1 - right.y0);
                if (left.y0 - right.y0).abs() > 0.15 * line_height {
                    continue;
                }
                let overlap = left.x1 - right.x0;
                // Kerning scales with the font size; the box height is 1.1 em.
                // (The recorded `height` field is the page height, so use the
                // glyph's own vertical extent.)
                let tolerance = 0.2 * ((left.y1 - left.y0) / 1.1);
                if overlap > tolerance && overlap > worst_overlap {
                    worst_overlap = overlap;
                    worst_desc = format!(
                        "page {page}: glyphs overlap {overlap:.2}pt (tolerance {tolerance:.2}pt) \
                         at x {:.2}..{:.2} vs {:.2}..{:.2}, y {:.2}",
                        left.x0, left.x1, right.x0, right.x1, left.y0
                    );
                }
            }
        }
    }
    assert!(
        worst_overlap == 0.0,
        "adjacent continuation text overlaps beyond kerning: {worst_desc}"
    );

    // The table's right edge stays inside the content box: the 612 pt folio
    // page less its 28 pt padding on each side puts the right content edge at
    // 584 pt, and no glyph may cross it.
    let right_edge = lines.iter().map(|line| line.x1).fold(0.0f64, f64::max);
    assert!(
        right_edge <= 584.5,
        "the continuation table runs past the right content edge: rightmost glyph ends at {right_edge:.2}pt"
    );

    // Every value of the proof row prints on one line. The row-number column
    // (x 28..50) holds the header "#" above and row 11's number below, so row
    // 11's baseline is the lowest cluster there. A wrapped cell's next line
    // lands one line pitch below the row's baseline (about 8 pt at this
    // size), while the following row begins a full row height further down
    // (about 14 pt with padding and borders): nothing may print in the window
    // a wrap of row 11 would land in. The subtotal row below may wrap its long
    // label; it is not the proof row.
    let mut number_column_ys: Vec<f64> = lines
        .iter()
        .filter(|line| line.x0 >= 28.0 && line.x0 < 50.0)
        .map(|line| line.y0)
        .collect();
    number_column_ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
    number_column_ys.dedup_by(|a, b| (*a - *b).abs() < 1.5);
    let Some(&row_baseline) = number_column_ys.first() else {
        panic!("no glyphs in the row-number column");
    };
    let wrapped: Vec<&TextBounds> = lines
        .iter()
        .filter(|line| line.y0 < row_baseline - 1.5 && line.y0 > row_baseline - 10.5)
        .collect();
    assert!(
        wrapped.is_empty(),
        "row 11 wraps: {} text runs print one line pitch below its baseline",
        wrapped.len()
    );
}
