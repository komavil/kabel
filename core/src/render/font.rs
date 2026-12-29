// SPDX-License-Identifier: AGPL-3.0-or-later
//! Police embarquée (Liberation Sans 2.1.5, SIL OFL 1.1, métriques identiques à Arial) et tracé du texte.
//!
//! Le canvas du TypeScript demandait « Arial, Roboto, Liberation Sans, DejaVu Sans… » à la police système ; ici la
//! police est dans le crate (`assets/fonts`), donc le rendu est le même sur toutes les machines.

use ab_glyph::{Font, FontRef, OutlineCurve};
use std::sync::OnceLock;
use tiny_skia::{Path, PathBuilder};

static REGULAR: &[u8] = include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../../assets/fonts/LiberationSans-Bold.ttf");

fn font(bold: bool) -> &'static FontRef<'static> {
    static R: OnceLock<FontRef<'static>> = OnceLock::new();
    static B: OnceLock<FontRef<'static>> = OnceLock::new();
    if bold {
        B.get_or_init(|| FontRef::try_from_slice(BOLD).expect("Liberation Sans Bold"))
    } else {
        R.get_or_init(|| FontRef::try_from_slice(REGULAR).expect("Liberation Sans Regular"))
    }
}

fn units_per_em(f: &FontRef<'_>) -> f32 {
    f.units_per_em().unwrap_or(2048.0)
}

/// Largeur du texte en points pour une police de `size` points (`measureText(t).width`) : avances + crénage.
pub fn measure(text: &str, size: f64, bold: bool) -> f64 {
    let f = font(bold);
    let scale = size / f64::from(units_per_em(f));
    let mut w = 0f32;
    let mut prev = None;
    for c in text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = prev {
            w += f.kern_unscaled(p, id);
        }
        w += f.h_advance_unscaled(id);
        prev = Some(id);
    }
    f64::from(w) * scale
}

/// `sTypoAscender` / `sTypoDescender` de la table OS/2 (unités de police).
fn typo_metrics(bytes: &[u8]) -> Option<(f64, f64)> {
    let be16 = |o: usize| bytes.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let be32 = |o: usize| bytes.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let tables = usize::from(be16(4)?);
    for i in 0..tables {
        let rec = 12 + 16 * i;
        if bytes.get(rec..rec + 4)? == b"OS/2" {
            let off = be32(rec + 8)? as usize;
            let asc = be16(off + 68)? as i16;
            let desc = be16(off + 70)? as i16;
            return Some((f64::from(asc), f64::from(desc)));
        }
    }
    None
}

/// Décalage de la ligne de base sous le point d'ancrage pour `textBaseline = "middle"` : milieu de la boîte
/// ascendante / descendante typographique (table OS/2, comme Skia dans @napi-rs/canvas, référence des tests du
/// TypeScript), soit (sTypoAscender + sTypoDescender) / 2, descendante négative. Repli sur hhea si OS/2 manque.
pub fn middle_to_baseline(size: f64, bold: bool) -> f64 {
    let f = font(bold);
    let upem = f64::from(units_per_em(f));
    let (ascent, descent) = typo_metrics(if bold { BOLD } else { REGULAR })
        .unwrap_or((f64::from(f.ascent_unscaled()), f64::from(f.descent_unscaled())));
    (ascent + descent) / 2.0 * size / upem
}

/// Contours du texte, ligne de base en `baseline`, début du texte en `x` (points).
pub fn text_path(text: &str, x: f64, baseline: f64, size: f64, bold: bool) -> Option<Path> {
    let f = font(bold);
    let scale = (size / f64::from(units_per_em(f))) as f32;
    let mut pb = PathBuilder::new();
    let mut pen = x as f32;
    let base = baseline as f32;
    let mut prev = None;
    for c in text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = prev {
            pen += f.kern_unscaled(p, id) * scale;
        }
        if let Some(outline) = f.outline(id) {
            let pt = |p: ab_glyph::Point| (pen + p.x * scale, base - p.y * scale);
            let mut last: Option<(f32, f32)> = None;
            for curve in &outline.curves {
                let (start, end) = match curve {
                    OutlineCurve::Line(a, b) => (pt(*a), pt(*b)),
                    OutlineCurve::Quad(a, _, b) => (pt(*a), pt(*b)),
                    OutlineCurve::Cubic(a, _, _, b) => (pt(*a), pt(*b)),
                };
                if last != Some(start) {
                    if last.is_some() {
                        pb.close();
                    }
                    pb.move_to(start.0, start.1);
                }
                match curve {
                    OutlineCurve::Line(_, _) => pb.line_to(end.0, end.1),
                    OutlineCurve::Quad(_, c, _) => {
                        let c = pt(*c);
                        pb.quad_to(c.0, c.1, end.0, end.1);
                    }
                    OutlineCurve::Cubic(_, c1, c2, _) => {
                        let (c1, c2) = (pt(*c1), pt(*c2));
                        pb.cubic_to(c1.0, c1.1, c2.0, c2.1, end.0, end.1);
                    }
                }
                last = Some(end);
            }
            if last.is_some() {
                pb.close();
            }
        }
        pen += f.h_advance_unscaled(id) * scale;
        prev = Some(id);
    }
    pb.finish()
}
