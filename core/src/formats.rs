// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formats d'étiquettes, résolution de la D110 et géométrie (portage de `src/formats.ts`).

use crate::i18n::{translate, Lang, Msg};
use crate::types::{FlagLayout, LabelSize, SizeKind, Zone};

/// Résolution de la D110 : 203 dpi = 8 points par millimètre.
pub const DPMM: f64 = 8.0;
/// Tête de la D110 : 96 points = 12 mm imprimables en travers du rouleau.
pub const D110_HEAD_PX: u32 = 96;

/// `Math.round` de JavaScript (moitié arrondie vers +∞, y compris pour les négatifs).
pub fn js_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// Millimètres → points (8 points/mm), arrondi comme `Math.round`.
pub fn mm_to_px(mm: f64) -> i64 {
    js_round(mm * DPMM) as i64
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormatPreset {
    pub id: &'static str,
    pub label: String,
    pub size: LabelSize,
}

const fn rect(width_mm: f64, length_mm: f64) -> LabelSize {
    LabelSize { width_mm, length_mm, kind: SizeKind::Rect, wrap_mm: None, flag_b_mirror: None, flag_layout: None, tail_first: None }
}

/// Étiquette câble drapeau Niimbot **U11** (U12 à U15 = même forme, autres couleurs), d'après le visuel officiel
/// <https://www.niimbotlabel.com/products/niimbot%E2%84%A2-d11-label-sticker-refills> : 12,5 × 109 mm, 65 par
/// rouleau, face 1 (0-37 mm) | face 2 (37-74 mm) | queue de 35 mm (7 mm de large, centrée, non imprimée).
pub const U11: LabelSize = LabelSize {
    width_mm: 12.5,
    length_mm: 109.0,
    kind: SizeKind::Flag,
    wrap_mm: Some(35.0),
    flag_b_mirror: Some(true),
    flag_layout: Some(FlagLayout::U11),
    tail_first: Some(false),
};

/// Formats préréglés (largeur x longueur, comme sur les rouleaux Niimbot).
///
/// Écart avec le TypeScript : le format U11 est ajouté, et l'ancien format drapeau (`12.5x109`, A | zone enroulée
/// | B) est gardé sous un nom explicite pour les modèles déjà enregistrés.
pub fn formats(lang: Lang) -> Vec<FormatPreset> {
    vec![
        FormatPreset { id: "12x40", label: "12 × 40 mm".into(), size: rect(12.0, 40.0) },
        FormatPreset { id: "12x30", label: "12 × 30 mm".into(), size: rect(12.0, 30.0) },
        FormatPreset { id: "12x22", label: "12 × 22 mm".into(), size: rect(12.0, 22.0) },
        FormatPreset { id: "15x30", label: "15 × 30 mm".into(), size: rect(15.0, 30.0) },
        FormatPreset { id: "14x50", label: "14 × 50 mm".into(), size: rect(14.0, 50.0) },
        FormatPreset { id: "u11", label: translate(lang, "U11 — câble drapeau 12,5 × 109 mm (37 + 37 + queue 35)").into(), size: U11 },
        FormatPreset {
            id: "12.5x109",
            label: translate(lang, "Ancien câble drapeau 12,5 × 109 mm (A | zone enroulée | B)").into(),
            size: LabelSize { width_mm: 12.5, length_mm: 109.0, kind: SizeKind::Flag, wrap_mm: Some(35.0), flag_b_mirror: Some(true), flag_layout: None, tail_first: None },
        },
    ]
}

/// Format préréglé par identifiant.
pub fn format_size(id: &str) -> Option<LabelSize> {
    formats(Lang::Fr).into_iter().find(|f| f.id == id).map(|f| f.size)
}

/// Taille de l'image « étiquette entière » en points (orientation de lecture : longueur horizontale) : (largeur, hauteur).
pub fn label_px(size: &LabelSize) -> (u32, u32) {
    (mm_to_px(size.length_mm).max(0) as u32, mm_to_px(size.width_mm).max(0) as u32)
}

/// Bande réellement imprimée en travers : la tête fait `head_px` points, centrée sur le rouleau.
/// Une étiquette plus large que la tête (15, 14, 12,5 mm) perd ses bords haut et bas. Renvoie (haut, hauteur).
pub fn print_band(size: &LabelSize, head_px: u32) -> (u32, u32) {
    let full = mm_to_px(size.width_mm).max(0) as u32;
    if full <= head_px {
        (0, full)
    } else {
        ((full - head_px) / 2, head_px)
    }
}

/// Géométrie d'une étiquette drapeau : longueur d'une face (drapeau) et de la zone enroulée / queue.
/// Ancien format : drapeau A | zone enroulée | drapeau B. U11 : face 1 | face 2 | queue (voir [`flag_parts`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlagGeometry {
    pub face_mm: f64,
    pub wrap_mm: f64,
}

/// Position (début en mm) des parties d'une étiquette drapeau le long de l'étiquette, dans l'image en orientation
/// de lecture (avant l'éventuel retournement « queue en premier »).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlagParts {
    pub layout: FlagLayout,
    pub face_mm: f64,
    pub wrap_mm: f64,
    /// Face dessinée telle que conçue dans l'éditeur (« drapeau A » : câble à droite).
    pub design_x: f64,
    /// Face en miroir de la conception (câble à gauche) si `flagBMirror` n'est pas `false`.
    pub mirror_x: f64,
    /// Zone enroulée (ancien format, imprimée) ou queue (U11, jamais imprimée).
    pub wrap_x: f64,
}

/// Parties d'une étiquette drapeau.
///
/// - Ancien format (`split`) : drapeau A (conception) à 0, zone enroulée à `face`, drapeau B (miroir) à
///   `face + wrap`.
/// - **U11** : face 1 à 0, face 2 à `face`, queue à `2 × face`. La queue s'enroule autour du câble depuis le bout
///   de la face 2 (x = 74 mm) ; la face 2 se replie dos à dos sur la face 1 le long du trait à 37 mm. Ce pli est
///   une rotation de 180° autour du trait (axe dans la largeur) : le point x = 37 + d vient derrière x = 37 - d, à la
///   même hauteur. Vu de l'autre côté du drapeau, la gauche et la droite s'inversent une seconde fois : la face 2 se
///   lit donc **à l'endroit, sans rotation ni miroir des glyphes** (simple translation). Seul le côté câble change :
///   le bout x = 74 de la face 2 (côté câble) arrive sur le bout x = 0 de la face 1. Le câble est à droite de la
///   face 2 telle qu'imprimée, et à gauche de la face 1. La conception (drapeau A, câble à droite) va donc sur la
///   face 2, et la face 1 reçoit sa disposition en miroir gauche/droite (positions et flèches inversées, texte à
///   l'endroit) : « ICI » reste côté câble et les flèches sont de sens opposé, comme sur l'ancien format.
pub fn flag_parts(size: &LabelSize) -> FlagParts {
    let g = flag_geometry(size);
    let layout = size.flag_layout.unwrap_or_default();
    match layout {
        FlagLayout::Split => FlagParts { layout, face_mm: g.face_mm, wrap_mm: g.wrap_mm, design_x: 0.0, mirror_x: g.face_mm + g.wrap_mm, wrap_x: g.face_mm },
        FlagLayout::U11 => FlagParts { layout, face_mm: g.face_mm, wrap_mm: g.wrap_mm, design_x: g.face_mm, mirror_x: 0.0, wrap_x: 2.0 * g.face_mm },
    }
}

pub fn flag_geometry(size: &LabelSize) -> FlagGeometry {
    let wrap = 0f64.max(size.wrap_mm.unwrap_or(35.0).min(size.length_mm - 10.0));
    FlagGeometry { face_mm: (size.length_mm - wrap) / 2.0, wrap_mm: wrap }
}

/// Zone d'édition du modèle : un drapeau pour une étiquette drapeau, l'étiquette entière sinon. (largeur, hauteur) en mm.
pub fn edit_area(size: &LabelSize, zone: Zone) -> (f64, f64) {
    if size.kind != SizeKind::Flag {
        return (size.length_mm, size.width_mm);
    }
    let g = flag_geometry(size);
    (if zone == Zone::Wrap { g.wrap_mm } else { g.face_mm }, size.width_mm)
}

/// Contrôle d'un format (personnalisé ou importé) : `None` si valide.
pub fn validate_size(size: &LabelSize) -> Option<Msg> {
    if !(size.width_mm >= 5.0 && size.width_mm <= 50.0) {
        return Some(Msg::new("Largeur hors limites (5 à 50 mm)."));
    }
    if !(size.length_mm >= 10.0 && size.length_mm <= 300.0) {
        return Some(Msg::new("Longueur hors limites (10 à 300 mm)."));
    }
    let wrap = size.wrap_mm.unwrap_or(0.0);
    if size.kind == SizeKind::Flag && !(wrap >= 5.0 && wrap < size.length_mm - 10.0) {
        return Some(Msg::new("Zone enroulée hors limites."));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrondi_js() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert_eq!(mm_to_px(12.5), 100);
    }

    #[test]
    fn bande_et_zone() {
        let pdu = format_size("15x30").unwrap();
        assert_eq!(print_band(&pdu, 96), (12, 96));
        let u11 = format_size("u11").unwrap();
        assert_eq!(flag_geometry(&u11), FlagGeometry { face_mm: 37.0, wrap_mm: 35.0 });
        let p = flag_parts(&u11);
        assert_eq!((p.mirror_x, p.design_x, p.wrap_x), (0.0, 37.0, 74.0));
        let old = flag_parts(&format_size("12.5x109").unwrap());
        assert_eq!((old.design_x, old.wrap_x, old.mirror_x), (0.0, 37.0, 72.0));
        let flag = format_size("12.5x109").unwrap();
        assert_eq!(flag_geometry(&flag), FlagGeometry { face_mm: 37.0, wrap_mm: 35.0 });
        assert_eq!(edit_area(&flag, Zone::Wrap), (35.0, 12.5));
        assert!(validate_size(&LabelSize { wrap_mm: Some(100.0), ..flag }).is_some());
        assert!(validate_size(&rect(4.0, 20.0)).is_some());
    }
}
