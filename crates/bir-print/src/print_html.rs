//! HTML print preparation shared by the app shell and the print proofs.
//!
//! `prepare_html` adds the A4 paper rules; `staticize` turns the prepared
//! print HTML into script-free, pre-filled markup that print engines render
//! identically. The app shell calls the same functions these proofs use, so
//! the proof path cannot drift from the printed product path.

pub const PAPER_WIDTH_PT: f32 = 595.28;
pub const PAPER_HEIGHT_PT: f32 = 841.89;
const SAFETY_PT: f32 = 10.0;

/// The sheets as printed pages: no margin, one A4 page per sheet and nothing
/// else. The paper style gives a sheet its safety padding on top of its
/// height, which would make it taller than the page and spill each one onto a
/// second page: here the padding is inside the height, which stays just under
/// the page's, and the only page breaks are the ones between sheets.
pub const PRINT_CSS: &str = "<style id=\"pdf-print\">@page{size:A4;margin:0}html,body{width:595.28pt !important;\
margin:0 !important;padding:0 !important;background:#fff !important}.sheet{margin:0 !important;box-shadow:none !important;\
box-sizing:border-box !important;width:595.28pt !important;height:841pt !important;overflow:hidden !important;\
break-inside:avoid;break-after:auto !important;page-break-after:auto !important}\
.sheet+.sheet{break-before:page;page-break-before:always}.sheet::after{content:none !important}</style>";

/// Put the browser-print stylesheet last in the head, where the app's print
/// path applies it.
pub fn inject_print_css(html: &str) -> String {
    match html.rfind("</head>") {
        Some(at) => format!("{}{PRINT_CSS}{}", &html[..at], &html[at..]),
        None => format!("{PRINT_CSS}{html}"),
    }
}

/// The sheet's native `@page size` (e.g. 612pt × 936pt folio).
fn document_sheet_size(html: &str) -> Option<(f32, f32)> {
    let rest = &html[html.find("@page")?..];
    let rest = &rest[rest.find("size:")? + 5..];
    let end = rest.find([';', '}'])?;
    let mut parts = rest[..end].split_whitespace();
    let w = parts.next()?.trim_end_matches("pt").parse::<f32>().ok()?;
    let h = parts.next()?.trim_end_matches("pt").parse::<f32>().ok()?;
    Some((w, h))
}

fn fit_scale(native: (f32, f32)) -> f32 {
    let sx = (PAPER_WIDTH_PT - 2.0 * SAFETY_PT) / native.0;
    let sy = (PAPER_HEIGHT_PT - 2.0 * SAFETY_PT) / native.1;
    sx.min(sy).min(1.0)
}

fn fit_css(native: (f32, f32)) -> String {
    let scale = fit_scale(native);
    let page_rule = page_scale_rule(native, scale);
    format!(
        "@page{{size:{w:.2}pt {h:.2}pt;margin:0}}\
html,body{{width:{w:.2}pt;margin:0 auto;padding:0;background:#fff}}\
body>:not(.sheet){{display:none !important}}\
.sheet{{position:relative;width:{w:.2}pt;height:{sheet_h:.2}pt;box-sizing:border-box;overflow:hidden;background:#fff;padding-top:{safety:.0}pt;break-after:page;page-break-after:always}}\
.sheet:last-of-type{{break-after:auto;page-break-after:auto}}\
.sheet-flow{{height:auto;min-height:{sheet_h:.2}pt;overflow:visible}}\
@media print{{.sheet-flow{{min-height:0}}}}\
{page_rule}",
        w = PAPER_WIDTH_PT,
        h = PAPER_HEIGHT_PT,
        sheet_h = PAPER_HEIGHT_PT - 1.0,
        safety = SAFETY_PT,
    )
}

/// The `.sheet>.page` scale rule for the engine this binary prints through
/// (the host is compiled per system). WebKit needs `transform:scale`; a
/// transform keeps the page's native box, so it is centred as `margin:0
/// auto` did, and its bottom edge is pulled up by what the scale shrinks so
/// a `.sheet-flow` wraps the painted size. Chromium keeps `zoom`.
fn page_scale_rule(native: (f32, f32), scale: f32) -> String {
    if cfg!(any(target_os = "windows", target_os = "android")) {
        format!(
            ".sheet>.page{{zoom:{scale:.4};margin:0 auto;break-after:auto;page-break-after:auto}}"
        )
    } else {
        let left = ((PAPER_WIDTH_PT - native.0 * scale) / 2.0).max(0.0);
        let bottom = (1.0 - scale) * native.1;
        format!(
            ".sheet>.page{{transform:scale({scale:.4});transform-origin:0 0;margin:0 0 -{bottom:.4}pt {left:.4}pt;break-after:auto;page-break-after:auto}}"
        )
    }
}

/// Screen-only extras (grey desk, gap and shadow between sheets, page label).
/// Inside `@media screen` and limited to `.sheet` margins/shadow, never its
/// height, so the print layout is exactly `fit_css`.
const SCREEN_CSS: &str = "@media screen{\
html{width:auto !important;background:#5f6368 !important}\
body{background:transparent !important;padding:24px 0 8px !important}\
.sheet{margin:0 auto 32px auto;box-shadow:0 6px 22px rgba(0,0,0,.45)}\
.sheet::after{content:attr(data-preview-label);position:absolute;right:8px;bottom:4px;\
font:600 9px -apple-system,sans-serif;color:#888;pointer-events:none}}";

/// Add the A4 paper CSS so the filled sheet prints one A4 page per form page.
/// Run [`staticize`] on the result to get the `.sheet`
/// wrappers and the script-free markup.
pub fn prepare_html(html: &str) -> String {
    let native = document_sheet_size(html).unwrap_or((612.0, 936.0));
    let style = format!(
        "<style id=\"preview-paper\">{}{}</style>",
        fit_css(native),
        SCREEN_CSS
    );
    match html.rfind("</head>") {
        Some(at) => format!("{}{}{}", &html[..at], style, &html[at..]),
        None => format!("{style}{html}"),
    }
}

/// Inject one form's override stylesheet after the paper rules, exactly where
/// the app print path places it.
pub fn inject_override(slug: &str, html: &str, css: &str) -> String {
    let tag = format!("<style id=\"form-override\" data-slug=\"{slug}\">{css}</style>");
    match html.rfind("</head>") {
        Some(at) => format!("{}{}{}", &html[..at], tag, &html[at..]),
        None => format!("{tag}{html}"),
    }
}

/// CSS for the span stand-ins. `.fi` already gives position:absolute;inset:0
/// plus the font; `fhN` gives size/line-height.
pub const STATIC_CSS: &str = ".fi.fs{display:flex;align-items:center;justify-content:flex-start;\
white-space:pre;overflow:hidden;box-sizing:border-box}.fi.fs.fc{justify-content:center}\
.fi.fs[data-overflow-of]{inset:0.75pt 1pt 0.75pt 1pt}";

pub fn staticize(html: &str) -> String {
    let html = strip_scripts(html);
    let html = inputs_to_spans(&html);
    let html = wrap_sheets(&html);
    let tag = format!("<style id=\"static-fields\">{STATIC_CSS}</style>");
    match html.rfind("</head>") {
        Some(at) => format!("{}{}{}", &html[..at], tag, &html[at..]),
        None => format!("{tag}{html}"),
    }
}

fn strip_scripts(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<script") {
        out.push_str(&rest[..start]);
        match rest[start..].find("</script>") {
            Some(end) => rest = &rest[start + end + "</script>".len()..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(" {name}=\"");
    let at = tag.find(&needle)? + needle.len();
    let end = tag[at..].find('"')?;
    Some(&tag[at..at + end])
}

fn inputs_to_spans(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<input") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start..start + end + 1];
        rest = &rest[start + end + 1..];
        let class = attr(tag, "class").unwrap_or("");
        if !class.split_whitespace().any(|c| c == "fi") {
            out.push_str(tag); // not a form field: leave it
            continue;
        }
        out.push_str("<span class=\"");
        out.push_str(class);
        out.push_str(" fs\"");
        for a in [
            "id",
            "style",
            "data-slot-index",
            "data-overflow-warning",
            "data-overflow-of",
            "data-rect-box",
        ] {
            if let Some(v) = attr(tag, a) {
                out.push_str(&format!(" {a}=\"{v}\""));
            }
        }
        if let Some(v) = attr(tag, "name") {
            if !v.is_empty() {
                out.push_str(&format!(" data-name=\"{v}\""));
            }
        }
        out.push('>');
        // Attribute-escaped text is valid element text (&amp; &quot; &lt;).
        out.push_str(attr(tag, "value").unwrap_or(""));
        out.push_str("</span>");
    }
    out.push_str(rest);
    out
}

/// Top-level pages are siblings `<div class="page …">` directly under body.
fn page_starts(html: &str) -> Vec<(usize, bool)> {
    let mut v = Vec::new();
    let mut from = 0;
    while let Some(i) = html[from..].find("<div class=\"page") {
        let at = from + i;
        let rest = &html[at + "<div class=\"page".len()..];
        if rest.starts_with('"') || rest.starts_with(' ') {
            let cls_end = rest.find('"').unwrap_or(0);
            let cls = &rest[..cls_end];
            v.push((
                at,
                // A plain continuation table may flow onto the next paper sheet;
                // a cloned-band continuation is already paginated as a fixed
                // paper grid, so `page-continuation-band` must not match here.
                cls.contains("page-receipt")
                    || cls
                        .split_whitespace()
                        .any(|part| part == "page-continuation"),
            ));
        }
        from = at + 4;
    }
    v
}

fn wrap_sheets(html: &str) -> String {
    let starts = page_starts(html);
    let n = starts.len();
    if n == 0 {
        return html.to_string();
    }
    let body_end = html.rfind("</body>").unwrap_or(html.len());
    let mut out = String::with_capacity(html.len() + n * 96);
    let mut cur = 0;
    for (i, (at, receipt)) in starts.iter().enumerate() {
        let mut before = &html[cur..*at];
        // A test-send warning is written before its page by bir-print. Move it inside the sheet: the wrapper's
        // ten-point top strip is reserved paper margin, so the warning never covers the form itself.
        let warning = before.ends_with(crate::frozen_html::TEST_SEND_WARNING_HTML);
        if warning {
            before = &before[..before.len() - crate::frozen_html::TEST_SEND_WARNING_HTML.len()];
        }
        out.push_str(before);
        if i > 0 {
            // close the previous sheet right before this page
            let trimmed = out.trim_end().len();
            out.truncate(trimmed);
            out.push_str("</div>\n");
        }
        out.push_str(&format!(
            "<div class=\"sheet{}\" data-preview-label=\"Page {} of {}\">",
            if *receipt { " sheet-flow" } else { "" },
            i + 1,
            n
        ));
        if warning {
            out.push_str(crate::frozen_html::TEST_SEND_WARNING_HTML);
        }
        cur = *at;
    }
    out.push_str(&html[cur..body_end]);
    out.push_str("</div>\n");
    out.push_str(&html[body_end..]);
    out
}

/// Files written by the old path (or `BIR_PREVIEW_HTML`) still carry
/// scripts/inputs; convert those, pass static ones through.
pub fn staticize_if_needed(html: String) -> String {
    if html.contains("<script") || html.contains("<input") {
        staticize(&html)
    } else {
        html
    }
}

/// `(span id, text)` for every field span, in document order.
pub fn field_map(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = html[from..].find(" fs\"") {
        let at = from + i;
        from = at + 4;
        let Some(gt) = html[at..].find('>') else {
            break;
        };
        let tag = &html[at..at + gt];
        let padded = format!(" {tag}");
        let Some(id) = attr(&padded, "id") else {
            continue;
        };
        let open = at + gt + 1;
        let Some(close) = html[open..].find("</span>") else {
            break;
        };
        out.push((id.to_string(), html[open..open + close].to_string()));
    }
    out
}

/// The text of `cell` in a static print document: its one span, or its
/// `<cell>-i` input span or `<cell>-s<slot>` comb spans in slot order.
/// Test-only proof helper.
pub fn cell_text(html: &str, cell: &str) -> String {
    let prefix = format!("{cell}-s");
    let mut slots: Vec<(usize, String)> = field_map(html)
        .into_iter()
        .filter_map(|(id, text)| {
            if id == cell || id == format!("{cell}-i") {
                return Some((0, text));
            }
            id.strip_prefix(&prefix)
                .and_then(|slot| slot.parse::<usize>().ok())
                .map(|slot| (slot, text))
        })
        .collect();
    slots.sort_by_key(|(slot, _)| *slot);
    slots.into_iter().map(|(_, text)| text).collect()
}

#[cfg(test)]
mod print_layout_tests {
    #[test]
    fn folio_sheets_scale_to_fit_a4() {
        let scale = super::fit_scale((612.0, 936.0));
        assert!((scale - (841.89 - 20.0) / 936.0).abs() < 1e-4);
        assert_eq!(super::fit_scale((400.0, 500.0)), 1.0);
    }

    #[test]
    fn the_scale_rule_matches_the_host_engine() {
        let css = super::fit_css((612.0, 936.0));
        if cfg!(any(target_os = "windows", target_os = "android")) {
            assert!(css.contains(".sheet>.page{zoom:"), "{css}");
            assert!(!css.contains(".sheet>.page{transform:scale("), "{css}");
        } else {
            assert!(css.contains(".sheet>.page{transform:scale("), "{css}");
            assert!(!css.contains(".sheet>.page{zoom:"), "{css}");
        }
    }

    #[test]
    fn reads_the_native_page_size_and_injects_paper_css() {
        let html =
            "<html><head><style>@page { size: 612pt 936pt; }</style></head><body></body></html>";
        assert_eq!(super::document_sheet_size(html), Some((612.0, 936.0)));
        let out = super::prepare_html(html);
        assert!(out.contains("id=\"preview-paper\""));
        assert!(out.find("preview-paper").unwrap() < out.find("</head>").unwrap());
    }

    #[test]
    fn sheet_flow_does_not_force_blank_trailing_print_page() {
        let css = super::fit_css((612.0, 936.0));
        assert!(
            css.contains("box-sizing:border-box"),
            "sheet must include padding-top inside its A4 height: {css}"
        );
        assert!(
            css.contains("@media print{.sheet-flow{min-height:0}}"),
            "flow sheets must not force a full-page min-height when printing: {css}"
        );
    }
}

#[cfg(test)]
mod tests {
    const DOC: &str = r##"<html><head></head><body><a class="doc-link" href="guide.html">Guide</a><div class="page page-1"><input type="text" class="fi fh4 fc" id="p1c1-i" style="inset:1pt" value="X"></div><div class="page page-2 page-receipt"><input type="text" class="fi fh22" id="p2c3-s0" data-slot-index="0" value="A&amp;B"></div><script>alert(1)</script></body></html>"##;

    #[test]
    fn inputs_become_positioned_spans_and_scripts_go() {
        let out = super::staticize(DOC);
        assert!(!out.contains("<script"));
        assert!(!out.contains("<input"));
        assert!(
            out.contains(r#"<span class="fi fh4 fc fs" id="p1c1-i" style="inset:1pt">X</span>"#)
        );
        assert!(out.contains(
            r#"<span class="fi fh22 fs" id="p2c3-s0" data-slot-index="0">A&amp;B</span>"#
        ));
        assert!(out.contains(r#"id="static-fields""#));
    }

    #[test]
    fn each_page_gets_one_labelled_sheet() {
        let out = super::staticize(DOC);
        assert_eq!(out.matches(r#"<div class="sheet"#).count(), 2);
        assert!(out.contains(
            r#"<div class="sheet" data-preview-label="Page 1 of 2"><div class="page page-1">"#
        ));
        assert!(out.contains(r#"<div class="sheet sheet-flow" data-preview-label="Page 2 of 2">"#));
        // Balanced: every sheet closes before </body>.
        let body = &out[out.find("<body>").unwrap()..out.find("</body>").unwrap()];
        assert_eq!(body.matches("<div").count(), body.matches("</div>").count());
    }
    #[test]
    fn overflow_spans_keep_marker_without_white_knockout_rule() {
        let doc = r##"<html><head></head><body><div class="page page-1"><input type="text" class="fi" readonly value="LONG TEXT" style="font-size:7.50pt;text-align:left;padding-left:1pt;z-index:1" data-overflow-of="p1c10" data-rect-box="1,2,3,4"><input type="text" class="fi" readonly value="CLONED LONG TEXT" style="font-size:7.50pt;text-align:left;padding-left:1pt;z-index:1" data-overflow-of="cont2-p1c10"></div></body></html>"##;
        let out = super::staticize(doc);
        assert!(out.contains(r#"data-overflow-of="p1c10""#));
        assert!(out.contains(r#"data-rect-box="1,2,3,4""#));
        assert!(out.contains(r#"data-overflow-of="cont2-p1c10""#));
        assert!(out.contains(".fi.fs[data-overflow-of]{inset:0.75pt 1pt 0.75pt 1pt}"));
        assert!(!out.contains("background:#fff;"));
        assert!(!out.contains("white-space:pre-line"));
    }

    #[test]
    fn continuation_page_gets_sheet_flow() {
        let doc = r##"<html><head></head><body><div class="page page-1"><input type="text" class="fi" id="p1c1" value="X"></div><div class="page page-continuation" id="page-continuation"><table><tr><td>Row 6</td></tr></table></div></body></html>"##;
        let out = super::staticize(doc);
        assert_eq!(out.matches(r#"<div class="sheet"#).count(), 2);
        assert!(out.contains(r#"<div class="sheet sheet-flow" data-preview-label="Page 2 of 2">"#));
    }

    #[test]
    fn band_continuation_page_stays_on_one_fixed_sheet() {
        let doc = r##"<html><head></head><body><div class="page page-1"><input type="text" class="fi" id="p1c1" value="X"></div><div class="page page-continuation-band" id="page-continuation-s0-p0"><input type="text" class="fi" id="c1" value="Row 6"></div></body></html>"##;
        let out = super::staticize(doc);
        assert!(out.contains(r#"<div class="sheet" data-preview-label="Page 2 of 2"><div class="page page-continuation-band"#));
        assert!(!out.contains(r#"<div class="sheet sheet-flow" data-preview-label="Page 2 of 2"><div class="page page-continuation-band"#));
    }
}
