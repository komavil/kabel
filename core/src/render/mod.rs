// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rendu d'une étiquette à 8 points/mm en noir et blanc pur (1 bit), portage de `src/render.ts`.
//!
//! Même algorithme que le TypeScript : on dessine en niveaux de gris anticrénelés (ici `tiny-skia`, pur Rust, au
//! lieu du canvas 2D), puis on binarise au seuil de luminance 140. Le texte utilise la police embarquée
//! (Liberation Sans, métriques d'Arial) ; les écarts au point près avec le canvas sont documentés dans le README.

mod bitmap;
pub mod font;

pub use bitmap::{Bitmap, PackedBits};

use crate::codes::{code128_modules, qr_matrix};
use crate::fields::{all_fields_empty, substitute};
use crate::formats::{flag_parts, js_round, label_px, print_band, D110_HEAD_PX, DPMM};
use crate::i18n::Msg;
use crate::icons::icon_def;
use crate::types::*;
use svgtypes::{SimplePathSegment, SimplifyingPathParser};
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};

/// Seuil de binarisation (luminance 0-255) : en dessous = point noir.
pub const THRESHOLD: f64 = 140.0;

/// Correction de la couverture du texte (exposant) : rapproche l'épaisseur des glyphes binarisés de celle du
/// canvas Skia de référence (mesuré sur les modèles fournis, voir `tests/oracle.rs`).
pub const TEXT_COVERAGE_GAMMA: f64 = 1.4;

/// Taille de police minimale (points) quand un texte est réduit pour tenir dans son cadre.
const MIN_FONT_PX: f64 = 7.0;

/// Résultat du rendu : image entière (longueur × largeur à 8 pts/mm) et avertissements (sans doublon).
#[derive(Clone, Debug)]
pub struct RenderResult {
    pub image: Bitmap,
    pub warnings: Vec<Msg>,
}

fn px(mm: f64) -> f64 {
    js_round(mm * DPMM)
}

#[derive(Clone, Copy, Debug)]
struct Placement {
    /// Décalage x (mm) de la zone dans l'étiquette.
    ox: f64,
    /// Largeur de la zone (mm) : sert au miroir.
    zone_w: f64,
    mirror: bool,
}

fn flip_align(a: Align) -> Align {
    match a {
        Align::Left => Align::Right,
        Align::Right => Align::Left,
        Align::Center => Align::Center,
    }
}

/// Version miroir (gauche ↔ droite) d'un élément dans une zone de largeur `w` : positions, alignement, flèches.
/// Les glyphes ne sont pas retournés : le texte reste à l'endroit.
pub fn mirror_element(el: &LabelElement, w: f64) -> LabelElement {
    match el {
        LabelElement::Text(e) => LabelElement::Text(TextElement { x: w - e.x - e.w, align: flip_align(e.align), ..e.clone() }),
        LabelElement::Barcode(e) => LabelElement::Barcode(BarcodeElement { x: w - e.x - e.w, ..e.clone() }),
        LabelElement::Frame(e) => LabelElement::Frame(FrameElement { x: w - e.x - e.w, ..e.clone() }),
        LabelElement::Arrow(e) => LabelElement::Arrow(ArrowElement {
            x: w - e.x - e.w,
            // Miroir de face : gauche ↔ droite seulement. Le pli d'un drapeau tourne autour d'un axe parallèle au
            // câble : le haut reste en haut sur les deux faces, une flèche haut / bas garde son sens (sinon les deux
            // faces d'un même drapeau indiqueraient des sens opposés le long du même câble).
            dir: match e.dir {
                ArrowDir::Right => ArrowDir::Left,
                ArrowDir::Left => ArrowDir::Right,
                d @ (ArrowDir::Up | ArrowDir::Down) => d,
            },
            ..e.clone()
        }),
        LabelElement::Qr(e) => LabelElement::Qr(QrElement { x: w - e.x - e.size, ..e.clone() }),
        LabelElement::Icon(e) => LabelElement::Icon(IconElement { x: w - e.x - e.size, ..e.clone() }),
        LabelElement::Line(e) => LabelElement::Line(LineElement { x1: w - e.x1, x2: w - e.x2, ..e.clone() }),
    }
}

/// Copie d'un élément posée dans une zone (`face1`, `face2`, `wrap`…).
pub fn with_zone(el: LabelElement, zone: Zone) -> LabelElement {
    let z = Some(zone);
    match el {
        LabelElement::Text(e) => LabelElement::Text(TextElement { zone: z, ..e }),
        LabelElement::Barcode(e) => LabelElement::Barcode(BarcodeElement { zone: z, ..e }),
        LabelElement::Frame(e) => LabelElement::Frame(FrameElement { zone: z, ..e }),
        LabelElement::Arrow(e) => LabelElement::Arrow(ArrowElement { zone: z, ..e }),
        LabelElement::Qr(e) => LabelElement::Qr(QrElement { zone: z, ..e }),
        LabelElement::Icon(e) => LabelElement::Icon(IconElement { zone: z, ..e }),
        LabelElement::Line(e) => LabelElement::Line(LineElement { zone: z, ..e }),
    }
}

struct Canvas {
    pixmap: Pixmap,
    black: Paint<'static>,
    white: Paint<'static>,
}

fn paint(v: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(v, v, v, 255);
    p.anti_alias = true;
    p
}

impl Canvas {
    fn new(w: u32, h: u32) -> Canvas {
        let mut pixmap = Pixmap::new(w.max(1), h.max(1)).expect("taille d'image valide");
        pixmap.fill(tiny_skia::Color::WHITE);
        Canvas { pixmap, black: paint(0), white: paint(255) }
    }

    fn clip(&self, x: f64, y: f64, w: f64, h: f64) -> Option<Mask> {
        let rect = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32)?;
        let mut m = Mask::new(self.pixmap.width(), self.pixmap.height())?;
        m.fill_path(&PathBuilder::from_rect(rect), FillRule::Winding, false, Transform::identity());
        Some(m)
    }

    /// `fillRect` (largeur ou hauteur négatives normalisées comme le canvas).
    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, white: bool, mask: Option<&Mask>) {
        let (x, w) = if w < 0.0 { (x + w, -w) } else { (x, w) };
        let (y, h) = if h < 0.0 { (y + h, -h) } else { (y, h) };
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            let p = if white { &self.white } else { &self.black };
            self.pixmap.fill_rect(r, p, Transform::identity(), mask);
        }
    }

    fn fill_path(&mut self, path: &Path, white: bool, ts: Transform, mask: Option<&Mask>) {
        let p = if white { &self.white } else { &self.black };
        self.pixmap.fill_path(path, p, FillRule::Winding, ts, mask);
    }

    /// Texte : couverture anticrénelée corrigée par [`TEXT_COVERAGE_GAMMA`] (Skia allège ainsi le texte en
    /// niveaux de gris), puis mélangée dans le rectangle de découpe `clip` (x, y, w, h).
    fn fill_text(&mut self, path: &Path, white: bool, clip: (f64, f64, f64, f64)) {
        let (pw, ph) = (self.pixmap.width(), self.pixmap.height());
        let Some(mut cov) = Mask::new(pw, ph) else { return };
        cov.fill_path(path, FillRule::Winding, true, Transform::identity());
        let x0 = clip.0.max(0.0).round() as u32;
        let y0 = clip.1.max(0.0).round() as u32;
        let x1 = ((clip.0 + clip.2).round().max(0.0) as u32).min(pw);
        let y1 = ((clip.1 + clip.3).round().max(0.0) as u32).min(ph);
        let target = if white { 255.0 } else { 0.0 };
        let gamma = TEXT_COVERAGE_GAMMA;
        let data = self.pixmap.data_mut();
        let cdata = cov.data();
        for yy in y0..y1 {
            for xx in x0..x1 {
                let i = (yy * pw + xx) as usize;
                let c = cdata[i];
                if c == 0 {
                    continue;
                }
                let a = (f64::from(c) / 255.0).powf(gamma);
                for k in 0..3 {
                    let v = f64::from(data[i * 4 + k]);
                    data[i * 4 + k] = (v * (1.0 - a) + target * a).round() as u8;
                }
            }
        }
    }

    fn stroke_path(&mut self, path: &Path, width: f64, ts: Transform) {
        let stroke = Stroke { width: width as f32, line_cap: LineCap::Butt, line_join: LineJoin::Miter, miter_limit: 10.0, dash: None };
        self.pixmap.stroke_path(path, &self.black, &stroke, ts, None);
    }

    /// Binarise : luminance < seuil = noir.
    fn to_bitmap(&self) -> Bitmap {
        let (w, h) = (self.pixmap.width(), self.pixmap.height());
        let mut b = Bitmap::new(w, h);
        for (i, p) in self.pixmap.pixels().iter().enumerate() {
            let c = p.demultiply();
            let a = f64::from(c.alpha()) / 255.0;
            let lum = (0.299 * f64::from(c.red()) + 0.587 * f64::from(c.green()) + 0.114 * f64::from(c.blue())) * a + 255.0 * (1.0 - a);
            b.data[i] = u8::from(lum < THRESHOLD);
        }
        b
    }
}

/// Taille de police (points) qui fait tenir `text` dans le cadre de `el` : hauteur de ligne, plafonnée par `maxSize`,
/// réduite pas à pas tant que la ligne la plus large déborde (comme le TypeScript).
fn fit_size(el: &TextElement, text: &str) -> f64 {
    let (w, h) = (px(el.w), px(el.h));
    let invert = el.invert == Some(true);
    let pad = if invert { 2f64.max(js_round(h * 0.12)) } else { 0.0 };
    let lines: Vec<&str> = text.split('\n').collect();
    let inner_w = w - 2.0 * pad;
    let line_h = h / lines.len() as f64;
    let max = match el.max_size {
        Some(m) if m != 0.0 => px(m),
        _ => f64::INFINITY,
    };
    let mut size = (line_h / 1.08).min(max);
    let widest = |s: f64| lines.iter().map(|l| font::measure(l, s, el.bold)).fold(f64::NEG_INFINITY, f64::max);
    let mut tw = widest(size);
    while tw > inner_w && size > MIN_FONT_PX {
        size = MIN_FONT_PX.max(size * 0.5f64.max(0.97f64.min(inner_w / tw)));
        tw = widest(size);
    }
    size
}

/// `forced` : taille imposée par le groupe d'alignement (`TextElement::group`), sinon celle qui tient dans le cadre.
fn draw_text(cv: &mut Canvas, el: &TextElement, text: &str, ox: f64, forced: Option<f64>, warnings: &mut Vec<Msg>) {
    let (x, y, w, h) = (px(ox + el.x), px(el.y), px(el.w), px(el.h));
    if w < 2.0 || h < 2.0 {
        return;
    }
    let mask = cv.clip(x, y, w, h);
    let invert = el.invert == Some(true);
    if invert {
        cv.fill_rect(x, y, w, h, false, mask.as_ref());
    }
    let pad = if invert { 2f64.max(js_round(h * 0.12)) } else { 0.0 };
    let lines: Vec<&str> = text.split('\n').collect();
    let inner_w = w - 2.0 * pad;
    let line_h = h / lines.len() as f64;
    let size = forced.unwrap_or_else(|| fit_size(el, text));
    let tw = lines.iter().map(|l| font::measure(l, size, el.bold)).fold(f64::NEG_INFINITY, f64::max);
    if tw > inner_w + 0.5 {
        warnings.push(Msg::new("Texte trop long, coupé : « {texte} ».").with("texte", lines.join(" ")));
    }
    let tx = match el.align {
        Align::Left => x + pad,
        Align::Right => x + w - pad,
        Align::Center => x + w / 2.0,
    };
    let to_baseline = font::middle_to_baseline(size, el.bold);
    for (i, l) in lines.iter().enumerate() {
        let lw = font::measure(l, size, el.bold);
        let start = match el.align {
            Align::Left => tx,
            Align::Right => tx - lw,
            Align::Center => tx - lw / 2.0,
        };
        let middle = y + line_h * (i as f64 + 0.5) + size * 0.04;
        if let Some(path) = font::text_path(l, start, middle + to_baseline, size, el.bold) {
            cv.fill_text(&path, invert, (x, y, w, h));
        }
    }
}

fn draw_qr(cv: &mut Canvas, value: &str, x: f64, y: f64, size: f64, warnings: &mut Vec<Msg>) {
    if value.is_empty() {
        return;
    }
    let m = match qr_matrix(value) {
        Ok(m) => m,
        Err(e) => {
            warnings.push(e);
            return;
        }
    };
    let n = m.len() as f64;
    let bx = px(size);
    let mut module = (bx / n).floor();
    if module < 1.0 {
        warnings.push(Msg::new("QR trop dense pour {mm} mm ({n} modules) : raccourcir le contenu.").with("mm", size).with("n", n));
        module = 1.0;
    } else if module < 2.0 {
        warnings.push(Msg::new("QR à 1 point par module : lisibilité incertaine, raccourcir le contenu ou agrandir le QR."));
    }
    let off = ((bx - n * module) / 2.0).floor();
    let (x0, y0) = (px(x) + off, px(y) + off);
    for (r, row) in m.iter().enumerate() {
        for (c, dark) in row.iter().enumerate() {
            if *dark {
                cv.fill_rect(x0 + c as f64 * module, y0 + r as f64 * module, module, module, false, None);
            }
        }
    }
}

fn draw_barcode(cv: &mut Canvas, value: &str, x: f64, y: f64, w: f64, h: f64, warnings: &mut Vec<Msg>) {
    if value.is_empty() {
        return;
    }
    let bits = match code128_modules(value) {
        Ok(b) => b.into_bytes(),
        Err(e) => {
            warnings.push(e);
            return;
        }
    };
    let bx = px(w);
    let len = bits.len() as f64;
    let mut module = (bx / len).floor();
    if module < 1.0 {
        warnings.push(Msg::new("Code-barres trop long pour {mm} mm : « {valeur} ».").with("mm", w).with("valeur", value));
        module = 1.0;
    }
    let off = 0f64.max(((bx - len * module) / 2.0).floor());
    let (x0, y0, hh) = (px(x) + off, px(y), px(h));
    let mask = cv.clip(px(x), y0, bx, hh);
    let mut i = 0;
    while i < bits.len() {
        if bits[i] == b'1' {
            let mut j = i;
            while j < bits.len() && bits[j] == b'1' {
                j += 1;
            }
            cv.fill_rect(x0 + i as f64 * module, y0, (j - i) as f64 * module, hh, false, mask.as_ref());
            i = j;
        } else {
            i += 1;
        }
    }
}

/// Tracé SVG (grille 24 × 24) → chemin.
fn svg_path(d: &str) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for seg in SimplifyingPathParser::from(d) {
        match seg.ok()? {
            SimplePathSegment::MoveTo { x, y } => pb.move_to(x as f32, y as f32),
            SimplePathSegment::LineTo { x, y } => pb.line_to(x as f32, y as f32),
            SimplePathSegment::CurveTo { x1, y1, x2, y2, x, y } => {
                pb.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32)
            }
            SimplePathSegment::Quadratic { x1, y1, x, y } => pb.quad_to(x1 as f32, y1 as f32, x as f32, y as f32),
            SimplePathSegment::ClosePath => pb.close(),
        }
    }
    pb.finish()
}

/// Rectangle aux coins arrondis (équivalent des quatre `arcTo` du TypeScript).
fn rounded_rect(x: f64, y: f64, w: f64, h: f64, r: f64) -> Option<Path> {
    let rr = r.min(w / 2.0).min(h / 2.0).max(0.0) as f32;
    let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
    let k = 0.552_284_8 * rr;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rr, y);
    pb.line_to(x + w - rr, y);
    pb.cubic_to(x + w - rr + k, y, x + w, y + rr - k, x + w, y + rr);
    pb.line_to(x + w, y + h - rr);
    pb.cubic_to(x + w, y + h - rr + k, x + w - rr + k, y + h, x + w - rr, y + h);
    pb.line_to(x + rr, y + h);
    pb.cubic_to(x + rr - k, y + h, x, y + h - rr + k, x, y + h - rr);
    pb.line_to(x, y + rr);
    pb.cubic_to(x, y + rr - k, x + rr - k, y, x + rr, y);
    pb.close();
    pb.finish()
}

fn draw_element(cv: &mut Canvas, raw: &LabelElement, values: &Values, p: Placement, groups: &GroupSizes, warnings: &mut Vec<Msg>) {
    let mirrored;
    let el = if p.mirror {
        mirrored = mirror_element(raw, p.zone_w);
        &mirrored
    } else {
        raw
    };
    let ox = p.ox;
    match el {
        LabelElement::Text(e) => {
            if all_fields_empty(&e.text, values) {
                return;
            }
            let t = substitute(&e.text, values);
            if !t.trim().is_empty() {
                let forced = e.group.as_ref().and_then(|g| groups.get(g)).copied();
                draw_text(cv, e, &t, ox, forced, warnings);
            }
        }
        LabelElement::Qr(e) => {
            if !all_fields_empty(&e.value, values) {
                draw_qr(cv, substitute(&e.value, values).trim(), ox + e.x, e.y, e.size, warnings);
            }
        }
        LabelElement::Barcode(e) => {
            if !all_fields_empty(&e.value, values) {
                draw_barcode(cv, substitute(&e.value, values).trim(), ox + e.x, e.y, e.w, e.h, warnings);
            }
        }
        LabelElement::Line(e) => {
            let t = 1f64.max(px(e.t));
            let (x1, x2, y1, y2) = (px(ox + e.x1), px(ox + e.x2), px(e.y1), px(e.y2));
            if y1 == y2 {
                let w = (x2 - x1).abs();
                cv.fill_rect(x1.min(x2), y1 - (t / 2.0).floor(), if w == 0.0 { t } else { w }, t, false, None);
            } else if x1 == x2 {
                cv.fill_rect(x1 - (t / 2.0).floor(), y1.min(y2), t, (y2 - y1).abs(), false, None);
            } else {
                let mut pb = PathBuilder::new();
                pb.move_to(x1 as f32, y1 as f32);
                pb.line_to(x2 as f32, y2 as f32);
                if let Some(path) = pb.finish() {
                    cv.stroke_path(&path, t, Transform::identity());
                }
            }
        }
        LabelElement::Frame(e) => {
            let t = 1f64.max(px(e.t));
            let (x, y, w, h) = (px(ox + e.x) + t / 2.0, px(e.y) + t / 2.0, px(e.w) - t, px(e.h) - t);
            let path = match e.r {
                Some(r) if r > 0.0 => rounded_rect(x, y, w, h, px(r)),
                _ => Rect::from_xywh(x as f32, y as f32, w as f32, h as f32).map(PathBuilder::from_rect),
            };
            if let Some(path) = path {
                cv.stroke_path(&path, t, Transform::identity());
            }
        }
        LabelElement::Icon(e) => {
            let def = icon_def(e.icon);
            let s = (px(e.size) / 24.0) as f32;
            let ts = Transform::from_row(s, 0.0, 0.0, s, px(ox + e.x) as f32, px(e.y) as f32);
            if let Some(path) = def.fill.and_then(svg_path) {
                cv.fill_path(&path, false, ts, None);
            }
            if let Some(path) = def.stroke.and_then(svg_path) {
                cv.stroke_path(&path, 2.0, ts);
            }
        }
        LabelElement::Arrow(e) => {
            let (x, y, w, h) = (px(ox + e.x), px(e.y), px(e.w), px(e.h));
            let pts: [(f64, f64); 7] = match e.dir {
                ArrowDir::Right | ArrowDir::Left => {
                    let head = (w * 0.5).min(h * 0.9);
                    let shaft = 2f64.max(js_round(h * 0.34));
                    let cy = y + h / 2.0;
                    let (s0, s1) = (cy - shaft / 2.0, cy + shaft / 2.0);
                    if e.dir == ArrowDir::Right {
                        [(x, s0), (x + w - head, s0), (x + w - head, y), (x + w, cy), (x + w - head, y + h), (x + w - head, s1), (x, s1)]
                    } else {
                        [(x + w, s0), (x + head, s0), (x + head, y), (x, cy), (x + head, y + h), (x + head, s1), (x + w, s1)]
                    }
                }
                ArrowDir::Up | ArrowDir::Down => {
                    // Même tracé, axes échangés : pointe en haut (Up) ou en bas (Down).
                    let head = (h * 0.5).min(w * 0.9);
                    let shaft = 2f64.max(js_round(w * 0.34));
                    let cx = x + w / 2.0;
                    let (s0, s1) = (cx - shaft / 2.0, cx + shaft / 2.0);
                    if e.dir == ArrowDir::Down {
                        [(s0, y), (s0, y + h - head), (x, y + h - head), (cx, y + h), (x + w, y + h - head), (s1, y + h - head), (s1, y)]
                    } else {
                        [(s0, y + h), (s0, y + head), (x, y + head), (cx, y), (x + w, y + head), (s1, y + head), (s1, y + h)]
                    }
                }
            };
            let mut pb = PathBuilder::new();
            pb.move_to(pts[0].0 as f32, pts[0].1 as f32);
            for (px_, py_) in &pts[1..] {
                pb.line_to(*px_ as f32, *py_ as f32);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                cv.fill_path(&path, false, Transform::identity(), None);
            }
        }
    }
}

/// Placements des éléments : étiquette simple, ou drapeau (deux faces, la seconde en miroir) + zone enroulée.
/// U11 : la queue ne s'imprime pas, aucun placement pour la zone `wrap`.
/// « face1 » / « face2 » : une seule face, la première / la seconde le long de l'étiquette (U11 : 0 et 37 mm ; ancien
/// format : drapeau A et drapeau B), jamais en miroir.
fn placements(size: &LabelSize, zone: Zone) -> Vec<Placement> {
    if size.kind != SizeKind::Flag {
        return if zone == Zone::Wrap { Vec::new() } else { vec![Placement { ox: 0.0, zone_w: size.length_mm, mirror: false }] };
    }
    let p = flag_parts(size);
    match zone {
        Zone::Wrap => match p.layout {
            FlagLayout::Split => vec![Placement { ox: p.wrap_x, zone_w: p.wrap_mm, mirror: false }],
            FlagLayout::U11 => Vec::new(),
        },
        Zone::Face1 => vec![Placement { ox: p.design_x.min(p.mirror_x), zone_w: p.face_mm, mirror: false }],
        Zone::Face2 => vec![Placement { ox: p.design_x.max(p.mirror_x), zone_w: p.face_mm, mirror: false }],
        Zone::Face => vec![
            Placement { ox: p.design_x, zone_w: p.face_mm, mirror: false },
            Placement { ox: p.mirror_x, zone_w: p.face_mm, mirror: size.flag_b_mirror != Some(false) },
        ],
    }
}

/// Étiquette entière (longueur × largeur à 8 pts/mm), binarisée, en orientation de lecture.
/// Taille commune de chaque groupe d'alignement : la plus petite des tailles qui tiennent, textes vides exclus.
type GroupSizes = std::collections::HashMap<String, f64>;

fn group_sizes(t: &Template, values: &Values) -> GroupSizes {
    let mut sizes = GroupSizes::new();
    for el in &t.elements {
        let LabelElement::Text(e) = el else { continue };
        let Some(g) = &e.group else { continue };
        if all_fields_empty(&e.text, values) {
            continue;
        }
        let text = substitute(&e.text, values);
        if text.trim().is_empty() {
            continue;
        }
        let s = fit_size(e, &text);
        sizes.entry(g.clone()).and_modify(|v| *v = v.min(s)).or_insert(s);
    }
    sizes
}

pub fn render_label(t: &Template, values: &Values) -> RenderResult {
    let (w, h) = label_px(&t.size);
    let groups = group_sizes(t, values);
    let mut cv = Canvas::new(w, h);
    let mut warnings: Vec<Msg> = Vec::new();
    let u11 = t.size.kind == SizeKind::Flag && t.size.flag_layout == Some(FlagLayout::U11);
    for el in &t.elements {
        let zone = el.zone().unwrap_or(Zone::Face);
        if u11 && zone == Zone::Wrap {
            warnings.push(Msg::new("Étiquette U11 : la queue ne s'imprime pas, élément « {id} » de la zone enroulée ignoré.").with("id", el.id()));
            continue;
        }
        for p in placements(&t.size, zone) {
            draw_element(&mut cv, el, values, p, &groups, &mut warnings);
        }
    }
    let mut unique: Vec<Msg> = Vec::new();
    for w in warnings {
        if !unique.contains(&w) {
            unique.push(w);
        }
    }
    let mut image = cv.to_bitmap();
    if w == 0 || h == 0 {
        image = Bitmap::new(w, h);
    }
    RenderResult { image, warnings: unique }
}

/// Image envoyée à l'imprimante : la bande imprimable (tête de `head_px` points, centrée) de l'étiquette entière,
/// en orientation de lecture ; l'encodeur la tourne (printDirection « left » de la D110). Étiquette drapeau avec
/// `tailFirst` : bande tournée de 180° (la queue sort en premier).
pub fn print_image(full: &Bitmap, size: &LabelSize, head_px: u32) -> Bitmap {
    let (top, h) = print_band(size, head_px);
    let band = if top == 0 && h == full.height { full.clone() } else { full.crop_rows(top, h) };
    if size.kind == SizeKind::Flag && size.tail_first == Some(true) {
        band.rotate_180()
    } else {
        band
    }
}

/// [`print_image`] avec la tête de la D110 (96 points).
pub fn print_image_d110(full: &Bitmap, size: &LabelSize) -> Bitmap {
    print_image(full, size, D110_HEAD_PX)
}

/// Image 1 bit compactée (8 points par octet, bit fort à gauche), en orientation de lecture.
pub fn pack_bits(b: &Bitmap) -> PackedBits {
    b.pack_bits()
}
