//! Flow-paper production for continuation, receipt and test-send output.
//!
//! The functions in this module produce the `FlowStrip` seam consumed by the
//! main fill. They use geometric sheet data only: no markup parser and no
//! browser text layout.

use std::fmt;

use crate::model::*;
use crate::ops::{PAPER_WIDTH_PT, fit_scale, fit_transform, writer_visible_clip_rect};

/// BIR's receipt confirmation, printed as one more page after the form.
/// `body_html` must already be sanitised by the caller, as in the HTML path.
#[derive(Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptPage {
    pub filename: String,
    pub subject: String,
    pub from: String,
    pub to: String,
    pub received_at: String,
    /// When the email arrived, already formatted for display; falls back to
    /// `received_at` when the row predates the column.
    pub email_received_at: Option<String>,
    /// Sender-authentication verdict in person-readable words.
    pub authentication_line: Option<String>,
    pub body_text: String,
    pub body_html: Option<String>,
}

impl fmt::Debug for ReceiptPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReceiptPage")
            .field("filename", &RedactedText(&self.filename))
            .field("subject", &RedactedText(&self.subject))
            .field("from", &RedactedText(&self.from))
            .field("to", &RedactedText(&self.to))
            .field("received_at", &RedactedText(&self.received_at))
            .field(
                "email_received_at",
                &self.email_received_at.as_deref().map(RedactedText),
            )
            .field(
                "authentication_line",
                &self.authentication_line.as_deref().map(RedactedText),
            )
            .field("body_text", &RedactedText(&self.body_text))
            .field("body_html", &self.body_html.as_deref().map(RedactedText))
            .finish()
    }
}

#[allow(clippy::too_many_arguments)]
fn text(
    id: impl Into<String>,
    value: impl Into<String>,
    x: f64,
    y: f64,
    w: f64,
    size: f64,
    weight: u16,
    colour: &str,
    align: TextAlign,
) -> TextData {
    let value = value.into();
    let font_fallback = crate::metrics::needs_font_fallback("Arimo", &value);
    TextData {
        id: id.into(),
        text: value,
        x,
        y,
        w,
        h: size * 1.35,
        face: "Arimo".to_string(),
        size,
        weight,
        italic: false,
        colour: colour.to_string(),
        align,
        anchor: TextAnchor::Baseline,
        anchor_y: crate::model::baseline_y_for_middle("Arimo", size, y + size * 1.05),
        pivot: [w / 2.0, size * 0.675],
        transform: IDENTITY_MATRIX,
        letter_spacing: 0.0,
        word_spacing: 0.0,
        line_height: size * 1.35,
        wrap: true,
        clip: false,
        font_fallback,
    }
}

fn strip_transform(width: f64, height: f64) -> [f64; 6] {
    let scale = fit_scale(width, height).expect("positive flow strip geometry");
    let left = ((PAPER_WIDTH_PT - width * scale) / 2.0).max(0.0);
    fit_transform(width, height, left, 10.0).expect("positive flow strip geometry")
}

/// Convert the committed physical-paper `content_bottom` into the y-down
/// coordinate frame of a flow strip's native folio. Flow strips use the
/// common centred A4 fit, so the inverse of that transform is exact for the
/// scale/translate matrices produced here.
pub(crate) fn strip_content_bottom_y(content_bottom: f64, width: f64, height: f64) -> Option<f64> {
    if !content_bottom.is_finite() || content_bottom <= 0.0 {
        return None;
    }
    let transform = strip_transform(width, height);
    let scale_y = transform[3];
    if scale_y.abs() <= f64::EPSILON {
        return None;
    }
    Some((content_bottom - transform[5]) / scale_y)
}

fn decode_entities(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// A plain-text rendering of the sanitised receipt body markup. This keeps
/// paragraph and list item boundaries without depending on an HTML engine.
fn receipt_html_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = rest[start + 1..start + end].trim();
        let name = tag
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "p" | "div" | "br" | "li" | "tr" | "h1" | "h2" | "h3" | "ul" | "ol"
        ) && !out.ends_with('\n')
            && !out.is_empty()
        {
            out.push('\n');
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    decode_entities(&out)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn horizontal_rule(x: f64, y: f64, width: f64, colour: &str) -> RuleData {
    RuleData::Path(PathRule {
        d: format!("M {x} {y} L {} {y}", x + width),
        fill: String::new(),
        stroke: colour.to_string(),
        stroke_width: 1.0,
        fill_rule: String::new(),
        matrix: IDENTITY_MATRIX,
    })
}

fn empty_receipt_strip(id: String, width: f64, height: f64) -> FlowStrip {
    let transform = strip_transform(width, height);
    FlowStrip {
        kind: FlowStripKind::Receipt,
        id,
        placement: FlowPlacement::Page,
        width,
        height,
        transform,
        clip: writer_visible_clip_rect(transform),
        rules: Vec::new(),
        captions: Vec::new(),
        cells: Vec::new(),
    }
}

fn append_word_piece(
    lines: &mut Vec<String>,
    current: &mut String,
    current_width: &mut f64,
    piece: &str,
    measure: &crate::metrics::TextMeasure,
    size: f64,
    available: f64,
) {
    let piece_width = measure.width(piece, size);
    if piece_width <= available {
        let space = if current.is_empty() {
            0.0
        } else {
            measure.width(" ", size)
        };
        if !current.is_empty() && *current_width + space + piece_width > available {
            lines.push(std::mem::take(current));
            *current_width = 0.0;
        }
        if !current.is_empty() {
            current.push(' ');
            *current_width += space;
        }
        current.push_str(piece);
        *current_width += piece_width;
        return;
    }

    if !current.is_empty() {
        lines.push(std::mem::take(current));
        *current_width = 0.0;
    }
    let mut piece_line = String::new();
    let mut piece_line_width = 0.0;
    for ch in piece.chars() {
        let ch_width = measure.width(&ch.to_string(), size);
        if !piece_line.is_empty() && piece_line_width + ch_width > available {
            lines.push(std::mem::take(&mut piece_line));
            piece_line_width = 0.0;
        }
        piece_line.push(ch);
        piece_line_width += ch_width;
    }
    *current = piece_line;
    *current_width = piece_line_width;
}

fn wrap_receipt_line(line: &str, width: f64, size: f64) -> Vec<String> {
    let measure = crate::metrics::TextMeasure {
        face: crate::metrics::Face::Arimo,
        word_spacing_pt: 0.0,
        letter_spacing_pt: 0.0,
    };
    let available = width.max(size);
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut current_width = 0.0;
    for word in line.split_whitespace() {
        append_word_piece(
            &mut lines,
            &mut current,
            &mut current_width,
            word,
            &measure,
            size,
            available,
        );
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn wrap_receipt_body(body: &str, width: f64, size: f64) -> Vec<String> {
    body.lines()
        .flat_map(|line| wrap_receipt_line(line, width, size))
        .collect()
}

/// Produce receipt confirmation pages. Geometry is in the same native folio
/// frame as the HTML receipt page; the transform applies the common A4 fit
/// and placement rule. Body text is measured with the committed font metrics,
/// wrapped like the oracle's `word-break:break-word` receipt text, and moved
/// onto following strips instead of advancing beyond the paper.
pub fn receipt_strips(receipt: &ReceiptPage, width: f64, height: f64) -> Vec<FlowStrip> {
    let mut strip = empty_receipt_strip("page-receipt".to_string(), width, height);
    let left = 36.0;
    let right = width - 36.0;
    let content_w = width - 72.0;
    let mut y = 28.0;
    strip.captions.push(text(
        "receipt-recipient-top",
        receipt.to.clone(),
        left,
        y,
        content_w,
        10.0,
        700,
        "#666666",
        TextAlign::Right,
    ));
    y += 16.0;
    strip
        .rules
        .push(horizontal_rule(left, y, content_w, "#999999"));
    y += 10.0;
    strip.captions.push(text(
        "receipt-subject",
        receipt.subject.clone(),
        left,
        y,
        content_w,
        17.0,
        700,
        "#000000",
        TextAlign::Left,
    ));
    y += 28.0;
    strip
        .rules
        .push(horizontal_rule(left, y, content_w, "#999999"));
    y += 8.0;
    let arrived = receipt
        .email_received_at
        .as_deref()
        .unwrap_or(receipt.received_at.as_str());
    strip.captions.push(text(
        "receipt-from",
        format!("{} <{}>", receipt.from, receipt.from),
        left,
        y,
        content_w * 0.68,
        10.5,
        700,
        "#000000",
        TextAlign::Left,
    ));
    strip.captions.push(text(
        "receipt-date",
        arrived.to_string(),
        right - content_w * 0.30,
        y,
        content_w * 0.30,
        10.5,
        400,
        "#000000",
        TextAlign::Right,
    ));
    y += 18.0;
    strip.captions.push(text(
        "receipt-to",
        format!("To: {}", receipt.to),
        left,
        y,
        content_w,
        10.5,
        400,
        "#000000",
        TextAlign::Left,
    ));
    y += 20.0;
    if let Some(authentication) = &receipt.authentication_line {
        strip.rules.push(RuleData::Rect(RectRule {
            x: left,
            y: y - 2.0,
            w: content_w,
            h: 22.0,
            fill: "#fffbeb".to_string(),
            stroke: "#a16207".to_string(),
            stroke_width: 1.0,
            matrix: IDENTITY_MATRIX,
        }));
        strip.captions.push(text(
            "receipt-authentication",
            authentication.clone(),
            left + 9.0,
            y + 4.0,
            content_w - 18.0,
            10.5,
            700,
            "#713f12",
            TextAlign::Left,
        ));
        y += 30.0;
    }
    let body = receipt
        .body_html
        .as_deref()
        .map(receipt_html_text)
        .filter(|body| !body.is_empty())
        .unwrap_or_else(|| receipt.body_text.clone());
    let body_size = 10.5;
    let line_height = body_size * 1.35;
    let lines = wrap_receipt_body(&body, content_w - 12.0, body_size);
    let mut strips = Vec::new();
    let bottom = height - 28.0;
    for (body_index, line) in lines.into_iter().enumerate() {
        if y + line_height > bottom && y > 28.0 {
            strips.push(strip);
            let page_number = strips.len() + 1;
            strip = empty_receipt_strip(format!("page-receipt-{page_number}"), width, height);
            y = 28.0;
        }
        strip.captions.push(text(
            format!("receipt-body-{body_index}"),
            line,
            left + 12.0,
            y,
            content_w - 12.0,
            body_size,
            400,
            "#000000",
            TextAlign::Left,
        ));
        y += line_height;
    }
    strips.push(strip);
    strips
}

fn inverse_matrix(matrix: [f64; 6]) -> [f64; 6] {
    let determinant = matrix[0] * matrix[3] - matrix[1] * matrix[2];
    assert!(
        determinant.is_finite() && determinant.abs() > f64::EPSILON,
        "flow strip transform must be invertible"
    );
    let a = matrix[3] / determinant;
    let b = -matrix[1] / determinant;
    let c = -matrix[2] / determinant;
    let d = matrix[0] / determinant;
    [
        a,
        b,
        c,
        d,
        -(a * matrix[4] + c * matrix[5]),
        -(b * matrix[4] + d * matrix[5]),
    ]
}

fn test_send_rule(width: f64, matrix: [f64; 6]) -> RuleData {
    RuleData::Rect(RectRule {
        x: 0.0,
        y: 0.0,
        w: width,
        h: 9.0,
        fill: "#ffffff".to_string(),
        stroke: String::new(),
        stroke_width: 0.0,
        matrix,
    })
}

fn test_send_caption(id: String, width: f64, matrix: [f64; 6]) -> TextData {
    let mut caption = text(
        id,
        "Test send: not filed. Nothing reached the BIR.",
        0.0,
        0.0,
        width,
        7.0,
        700,
        "#9f1239",
        TextAlign::Center,
    );
    caption.h = 9.0;
    caption.line_height = 9.0;
    caption.anchor_y = crate::model::baseline_y_for_middle("Arimo", caption.size, 4.5);
    caption.pivot = [0.0, 0.0];
    caption.transform = matrix;
    caption
}

/// Add the relay dry-run warning as an overlay strip on every base form page.
/// A test send is never confirmed, so the caller must not add a receipt strip.
pub fn apply_test_send_strips(filled: &mut FilledSheet) {
    for paper in &mut filled.papers {
        for strip in &mut paper.strips {
            if strip.kind == FlowStripKind::TestSend || strip.placement != FlowPlacement::Page {
                continue;
            }
            let inverse = inverse_matrix(strip.transform);
            strip.rules.insert(0, test_send_rule(paper.width, inverse));
            strip.captions.insert(
                0,
                test_send_caption(
                    format!("test-send-warning-{}", strip.id),
                    paper.width,
                    inverse,
                ),
            );
        }
        let paper_width = paper.width;
        let mut strips = Vec::new();
        for (page_index, _) in paper.pages.iter().enumerate() {
            strips.push(FlowStrip {
                kind: FlowStripKind::TestSend,
                id: format!("test-send-p{page_index}"),
                placement: FlowPlacement::Overlay { page_index },
                width: paper_width,
                height: 9.0,
                // The writer puts this strip in the sheet wrapper's reserved
                // paper margin above the scaled form page, not inside the
                // form page's own transform.
                transform: IDENTITY_MATRIX,
                clip: None,
                rules: vec![test_send_rule(paper_width, IDENTITY_MATRIX)],
                captions: vec![test_send_caption(
                    format!("test-send-warning-p{page_index}"),
                    paper_width,
                    IDENTITY_MATRIX,
                )],
                cells: Vec::new(),
            });
        }
        paper.strips.extend(strips);
    }
}
