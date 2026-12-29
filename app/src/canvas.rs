// SPDX-License-Identifier: AGPL-3.0-or-later
//! Aperçu d'étiquette sur un `<canvas>` : image 1 bit rendue par le cœur (8 points/mm), agrandie sans lissage,
//! avec les repères de la SPEC (§2.1, §7) : bandes rouges hors tête, pli entre les faces (tirets cyan), queue U11
//! grisée et rayée (non imprimée), sélection de l'éditeur (contour tireté cyan + 4 poignées).
//!
//! Étiquette U11 « queue en premier » : la queue est affichée à gauche (ordre de sortie), les faces à droite, à
//! l'endroit ; l'imprimante reçoit l'image tournée de 180° (`print_image` du cœur).

use crate::i18n::t;
use crate::model::{is_u11, U11_TAIL_WIDTH_MM};
use kabel_core::formats::{flag_parts, print_band, DPMM};
use kabel_core::render::Bitmap;
use kabel_core::types::*;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

/// Repères à dessiner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub head_px: u32,
    /// Sélection (mm, coordonnées de l'étiquette entière en orientation de lecture).
    pub selection: Option<(f64, f64, f64, f64)>,
}

/// Décalage d'affichage des faces (mm) : la largeur de la queue si elle est affichée en premier.
pub fn face_offset(size: &LabelSize) -> f64 {
    if is_u11(size) && size.tail_first == Some(true) {
        flag_parts(size).wrap_mm
    } else {
        0.0
    }
}

/// Point d'affichage (mm) → point de l'étiquette (mm) ; `None` sur la queue U11.
pub fn display_to_label(size: &LabelSize, x: f64, y: f64) -> Option<(f64, f64)> {
    if is_u11(size) {
        let p = flag_parts(size);
        let x2 = x - face_offset(size);
        if !(0.0..=2.0 * p.face_mm).contains(&x2) {
            return None;
        }
        return Some((x2, y));
    }
    Some((x, y))
}

fn ctx2d(c: &HtmlCanvasElement) -> Option<CanvasRenderingContext2d> {
    c.get_context("2d").ok().flatten().and_then(|x| x.dyn_into().ok())
}

/// Bitmap → canvas hors écran à la taille réelle (1 pixel = 1 point).
fn bitmap_canvas(b: &Bitmap) -> Option<HtmlCanvasElement> {
    let doc = crate::platform::document();
    let c: HtmlCanvasElement = doc.create_element("canvas").ok()?.dyn_into().ok()?;
    c.set_width(b.width.max(1));
    c.set_height(b.height.max(1));
    if b.width == 0 || b.height == 0 {
        return Some(c);
    }
    let ctx = ctx2d(&c)?;
    let rgba = b.to_rgba();
    let img = web_sys::ImageData::new_with_u8_clamped_array_and_sh(Clamped(&rgba), b.width, b.height).ok()?;
    ctx.put_image_data(&img, 0, 0).ok()?;
    Some(c)
}

/// Dessine l'aperçu de l'étiquette `full` (rendu du cœur) à l'échelle `zoom` (pixels CSS par point).
pub fn draw(target: &HtmlCanvasElement, size: &LabelSize, full: &Bitmap, zoom: f64, marks: &Marks) {
    let pt = zoom; // pixels par point
    let mm = DPMM * pt; // pixels par mm
    let w = (f64::from(full.width) * pt).round().max(1.0);
    let h = (f64::from(full.height) * pt).round().max(1.0);
    let dpr = crate::platform::window().device_pixel_ratio().clamp(1.0, 3.0);
    target.set_width((w * dpr).round() as u32);
    target.set_height((h * dpr).round() as u32);
    let st = target.style();
    let _ = st.set_property("width", &format!("{w}px"));
    let _ = st.set_property("height", &format!("{h}px"));
    let Some(ctx) = ctx2d(target) else { return };
    let _ = ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
    ctx.clear_rect(0.0, 0.0, w, h);
    ctx.set_image_smoothing_enabled(zoom < 1.0);
    let Some(src) = bitmap_canvas(full) else { return };
    let u11 = is_u11(size);
    let off = face_offset(size) * mm;
    // faces (ou étiquette entière)
    let (faces_w_pts, faces_w) = if u11 {
        let p = flag_parts(size);
        let pts = (2.0 * p.face_mm * DPMM).round();
        (pts, pts * pt)
    } else {
        (f64::from(full.width), w)
    };
    let _ = ctx.draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
        &src,
        0.0,
        0.0,
        faces_w_pts,
        f64::from(full.height),
        off,
        0.0,
        faces_w,
        h,
    );
    // bandes hors tête
    let (top, band_h) = print_band(size, marks.head_px);
    if top > 0 {
        ctx.set_fill_style_str("rgba(230,39,0,.45)");
        let y1 = f64::from(top) * pt;
        let y2 = f64::from(top + band_h) * pt;
        ctx.fill_rect(off, 0.0, faces_w, y1);
        ctx.fill_rect(off, y2, faces_w, h - y2);
    }
    // pli(s)
    if size.kind == SizeKind::Flag {
        let p = flag_parts(size);
        let folds: Vec<f64> = if u11 { vec![p.face_mm] } else { vec![p.face_mm, p.face_mm + p.wrap_mm] };
        ctx.set_stroke_style_str("#49afd9");
        ctx.set_line_width(2.0);
        let dash = js_sys::Array::of2(&6.0.into(), &4.0.into());
        let _ = ctx.set_line_dash(&dash);
        for f in folds {
            let x = off + f * mm;
            ctx.begin_path();
            ctx.move_to(x, 0.0);
            ctx.line_to(x, h);
            ctx.stroke();
        }
        let _ = ctx.set_line_dash(&js_sys::Array::new());
    }
    // queue U11 : 35 × 7 mm centrée, grisée et rayée, non imprimée
    if u11 {
        let p = flag_parts(size);
        let tx = if size.tail_first == Some(true) { 0.0 } else { 2.0 * p.face_mm * mm };
        let qw = p.wrap_mm * mm;
        let qh = U11_TAIL_WIDTH_MM * mm;
        let qy = (h - qh) / 2.0;
        ctx.save();
        ctx.begin_path();
        ctx.rect(tx, qy, qw, qh);
        ctx.clip();
        ctx.set_fill_style_str("#5b6670");
        ctx.fill_rect(tx, qy, qw, qh);
        ctx.set_stroke_style_str("#6f7b85");
        ctx.set_line_width((3.0 * pt / 2.0).max(1.5));
        let step = (10.0 * pt / 2.0).max(5.0);
        let mut i = -qh;
        while i < qw {
            ctx.begin_path();
            ctx.move_to(tx + i, qy + qh);
            ctx.line_to(tx + i + qh, qy);
            ctx.stroke();
            i += step;
        }
        // texte à la taille de la maquette (≈ 1/4 de la hauteur de la queue), réduit s'il déborde, masqué < 9 px
        let txt = t("queue 35 × 7 mm · non imprimée");
        let mut fs = (qh * 0.25).clamp(7.0, 22.0);
        ctx.set_font(&format!("700 {fs}px system-ui, sans-serif"));
        if let Ok(m) = ctx.measure_text(&txt) {
            if m.width() > qw * 0.92 {
                fs *= qw * 0.92 / m.width();
            }
        }
        if fs >= 9.0 {
            ctx.set_font(&format!("700 {fs}px system-ui, sans-serif"));
            ctx.set_text_align("center");
            ctx.set_text_baseline("middle");
            ctx.set_line_width(fs / 4.0);
            ctx.set_stroke_style_str("#2b3640");
            let _ = ctx.stroke_text(&txt, tx + qw / 2.0, qy + qh / 2.0);
            ctx.set_fill_style_str("#ffffff");
            let _ = ctx.fill_text(&txt, tx + qw / 2.0, qy + qh / 2.0);
        }
        ctx.restore();
    }
    // sélection
    if let Some((x, y, sw, sh)) = marks.selection {
        let (x, y, sw, sh) = (off + x * mm, y * mm, (sw * mm).max(2.0), (sh * mm).max(2.0));
        ctx.set_fill_style_str("rgba(73,175,217,.14)");
        ctx.fill_rect(x, y, sw, sh);
        ctx.set_stroke_style_str("#49afd9");
        ctx.set_line_width(2.0);
        let dash = js_sys::Array::of2(&5.0.into(), &3.0.into());
        let _ = ctx.set_line_dash(&dash);
        ctx.stroke_rect(x, y, sw, sh);
        let _ = ctx.set_line_dash(&js_sys::Array::new());
        ctx.set_fill_style_str("#ffffff");
        for (hx, hy) in [(x, y), (x + sw, y), (x, y + sh), (x + sw, y + sh)] {
            ctx.fill_rect(hx - 4.0, hy - 4.0, 8.0, 8.0);
            ctx.stroke_rect(hx - 4.0, hy - 4.0, 8.0, 8.0);
        }
    }
}

/// Point du canvas (coordonnées client) → mm d'affichage, pour une échelle `zoom` (pixels CSS par point).
pub fn client_to_mm(target: &HtmlCanvasElement, client_x: f64, client_y: f64, zoom: f64) -> (f64, f64) {
    let r = target.get_bounding_client_rect();
    let mm = DPMM * zoom;
    ((client_x - r.left()) / mm, (client_y - r.top()) / mm)
}

/// Miniature PNG (data URL) de l'étiquette entière, `max_w` pixels de large au plus (historique, comme 1.x).
pub fn thumb_data_url(full: &Bitmap, max_w: u32) -> String {
    let Some(src) = bitmap_canvas(full) else { return String::new() };
    let s = (f64::from(max_w) / f64::from(full.width.max(1))).min(1.0);
    let doc = crate::platform::document();
    let Ok(c) = doc.create_element("canvas") else { return String::new() };
    let c: HtmlCanvasElement = c.unchecked_into();
    let w = ((f64::from(full.width) * s).round() as u32).max(1);
    let h = ((f64::from(full.height) * s).round() as u32).max(1);
    c.set_width(w);
    c.set_height(h);
    if let Some(ctx) = ctx2d(&c) {
        let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&src, 0.0, 0.0, f64::from(w), f64::from(h));
    }
    c.to_data_url_with_type("image/png").unwrap_or_default()
}

/// Télécharge le PNG de l'image exacte envoyée à l'imprimante.
pub fn download_png(page: &Bitmap, name: String) {
    let Some(c) = bitmap_canvas(page) else { return };
    let cb = wasm_bindgen::closure::Closure::once_into_js(move |v: wasm_bindgen::JsValue| {
        if let Ok(blob) = v.dyn_into::<web_sys::Blob>() {
            crate::platform::download_blob(&name, &blob);
        }
    });
    let _ = c.to_blob(cb.unchecked_ref());
}
