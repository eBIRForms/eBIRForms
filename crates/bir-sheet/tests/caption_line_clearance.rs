//! Kind 4: form captions stay clear of dark rules/borders on all 44 forms.

use std::collections::BTreeMap;

use bir_sheet::{Op, TextAnchor, embedded_sheet, embedded_slugs, fill_sheet, layout};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::{FontRef, MetadataProvider, Tag};

const ARIMO_NORMAL: &[u8] = include_bytes!("../fonts/arimo-latin-wght-normal.ttf");
const ARIMO_ITALIC: &[u8] = include_bytes!("../fonts/arimo-latin-wght-italic.ttf");
const TINOS_400: &[u8] = include_bytes!("../fonts/tinos-latin-400-normal.ttf");
const TINOS_700: &[u8] = include_bytes!("../fonts/tinos-latin-700-normal.ttf");
const ARIMO_FALLBACK_NORMAL: &[u8] = include_bytes!("../fonts/arimo-symbols-fallback-normal.ttf");
const ARIMO_FALLBACK_ITALIC: &[u8] = include_bytes!("../fonts/arimo-symbols-fallback-italic.ttf");

const THIN_PT: f64 = 1.3;
const OVERLAP_PT: f64 = 0.3;
const SKIP_CROSS: &str = "_|-—–/\\()[]{}.,:;●";

fn is_dark_hex(col: &str) -> bool {
    let Some(hex) = col.strip_prefix('#') else {
        return false;
    };
    let full: String = if hex.len() == 3 {
        hex.chars().flat_map(|c| [c, c]).collect()
    } else if hex.len() == 6 {
        hex.to_string()
    } else {
        return false;
    };
    let r = u8::from_str_radix(&full[0..2], 16).ok();
    let g = u8::from_str_radix(&full[2..4], 16).ok();
    let b = u8::from_str_radix(&full[4..6], 16).ok();
    matches!((r, g, b), (Some(r), Some(g), Some(b)) if r < 128 && g < 128 && b < 128)
}

#[derive(Clone, Copy)]
struct Rect {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    horiz: bool,
}

fn inter(a: (f64, f64, f64, f64), b: Rect) -> (f64, f64) {
    let w = (a.2.min(b.x1) - a.0.max(b.x0)).max(0.0);
    let h = (a.3.min(b.y1) - a.1.max(b.y0)).max(0.0);
    (w, h)
}

/// A vendored face at the weight a run prints in.
struct Face {
    font: FontRef<'static>,
    coords: Vec<NormalizedCoord>,
}

impl Face {
    fn of(bytes: &'static [u8], weight: u16) -> Self {
        let font = FontRef::new(bytes).expect("vendored font");
        let weight = f32::from(weight.clamp(400, 700));
        let coords = font
            .axes()
            .location([(Tag::new(b"wght"), weight)])
            .coords()
            .to_vec();
        Face { font, coords }
    }

    fn location(&self) -> LocationRef<'_> {
        LocationRef::new(&self.coords)
    }
}

/// The face a run prints in, then the face that prints the characters the
/// first one lacks.
fn faces_for(face: &str, weight: u16, italic: bool) -> [Face; 2] {
    let bytes = if face.eq_ignore_ascii_case("tinos") {
        if weight >= 600 { TINOS_700 } else { TINOS_400 }
    } else if italic {
        ARIMO_ITALIC
    } else {
        ARIMO_NORMAL
    };
    let fallback = if italic {
        ARIMO_FALLBACK_ITALIC
    } else {
        ARIMO_FALLBACK_NORMAL
    };
    [Face::of(bytes, weight), Face::of(fallback, weight)]
}

#[test]
fn form_captions_do_not_cross_dark_lines() {
    let empty = BTreeMap::new();
    let mut by_slug: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut total = 0usize;

    for slug in embedded_slugs() {
        let sheet = embedded_sheet(slug).expect("embedded sheet");
        let filled = fill_sheet(&sheet, &empty).expect("blank fill");
        let pages = layout(&filled).expect("layout blank sheet");

        for (pi, page) in pages.iter().enumerate() {
            let mut lines = Vec::new();
            for op in &page.ops {
                if let Op::Rect(r) = op {
                    if !is_dark_hex(&r.fill) {
                        continue;
                    }
                    let m = r.matrix;
                    if m[1].abs() > 1e-4 || m[2].abs() > 1e-4 {
                        continue;
                    }
                    let x0 = m[0] * r.x + m[4];
                    let y0 = m[3] * r.y + m[5];
                    let x1 = m[0] * (r.x + r.w) + m[4];
                    let y1 = m[3] * (r.y + r.h) + m[5];
                    let (x0, x1) = (x0.min(x1), x0.max(x1));
                    let (y0, y1) = (y0.min(y1), y0.max(y1));
                    let w = x1 - x0;
                    let h = y1 - y0;
                    if w.min(h) <= THIN_PT && w.max(h) > 1.0 {
                        lines.push(Rect {
                            x0,
                            y0,
                            x1,
                            y1,
                            horiz: w >= h,
                        });
                    }
                }
            }

            for op in &page.ops {
                let Op::Text(t) = op else {
                    continue;
                };
                let m = t.matrix;
                if m[1].abs() > 1e-3 || m[2].abs() > 1e-3 {
                    continue;
                }
                let sx = m[0];
                let sy = m[3];
                let tx = m[4];
                let ty = m[5];

                // Each face's character map and glyph metrics in font units,
                // with one font unit at the run's size: what the page prints.
                let faces = faces_for(&t.face, t.weight, t.italic);
                let measures = faces.each_ref().map(|face| {
                    let metrics = face.font.metrics(Size::unscaled(), face.location());
                    (
                        face.font.charmap(),
                        face.font.glyph_metrics(Size::unscaled(), face.location()),
                        t.size / f64::from(metrics.units_per_em),
                        metrics,
                    )
                });
                let (_, _, unit, metrics) = &measures[0];
                let ascent = f64::from(metrics.ascent) * unit;
                let descent = f64::from(-metrics.descent).max(0.0) * unit;

                let base_y_local = match t.anchor {
                    TextAnchor::Baseline => t.anchor_y,
                    TextAnchor::Middle => t.anchor_y + (ascent - descent) / 2.0,
                    _ => t.anchor_y,
                };
                let base_y = sy * base_y_local + ty;

                let mut pen_x = t.x;
                for ch in t.text.chars() {
                    let glyph = measures
                        .iter()
                        .find_map(|(charmap, gm, unit, _)| Some((charmap.map(ch)?, gm, *unit)));
                    let adv = glyph
                        .and_then(|(gid, gm, unit)| Some(f64::from(gm.advance_width(gid)?) * unit))
                        .unwrap_or(t.size * 0.5);
                    let extra = if ch.is_whitespace() {
                        t.spacing.word + t.spacing.letter
                    } else {
                        t.spacing.letter
                    };
                    let step = adv + extra;
                    if ch.is_whitespace() || SKIP_CROSS.contains(ch) {
                        pen_x += step;
                        continue;
                    }
                    let gx0 = sx * pen_x + tx;
                    let gx1 = sx * (pen_x + adv) + tx;
                    let gw = (gx1 - gx0).abs();
                    // Use exact glyph outline bounds if available, else font ascent/descent
                    let (gy0, gy1) = glyph
                        .and_then(|(gid, gm, unit)| {
                            let b = gm.bounds(gid)?;
                            Some((
                                base_y - sy * f64::from(b.y_max) * unit,
                                base_y - sy * f64::from(b.y_min) * unit,
                            ))
                        })
                        .unwrap_or((base_y - sy * ascent, base_y + sy * descent));
                    let ink = (gx0 + 0.15 * gw, gy0, gx1 - 0.15 * gw, gy1);

                    // Ignore peso sign 'P' with its horizontal strike bar (< 8 pt wide)
                    for &lr in &lines {
                        if ch == 'P' && lr.horiz && (lr.x1 - lr.x0) < 8.0 {
                            continue;
                        }
                        let (iw, ih) = inter(ink, lr);
                        if iw > OVERLAP_PT && ih > OVERLAP_PT {
                            total += 1;
                            by_slug.entry(slug).or_default().push(format!(
                                "p{} '{}' in {:?} ({:.1}pt) crosses {} line by {:.2}pt at ({:.1},{:.1})",
                                pi + 1,
                                ch,
                                t.text,
                                t.size,
                                if lr.horiz { "H" } else { "V" },
                                iw.min(ih),
                                gx0,
                                base_y
                            ));
                            break;
                        }
                    }
                    pen_x += step;
                }
            }
        }
    }

    eprintln!(
        "TOTAL kind-4 caption-line hits: {total} across {} forms",
        by_slug.len()
    );
    let mut ranked: Vec<_> = by_slug.iter().collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
    for (slug, hits) in ranked {
        eprintln!("  {slug}: {} hits", hits.len());
        for h in hits {
            eprintln!("    {h}");
        }
    }
    assert_eq!(total, 0, "caption-line hits remain");
}
