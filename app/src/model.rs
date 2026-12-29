// SPDX-License-Identifier: AGPL-3.0-or-later
//! Logique de l'interface sans DOM (testée en natif) : réglages enregistrés (format de kabel 1.x), versions,
//! séries, géométrie des éléments dans l'éditeur, repérage d'un texte touché sur l'aperçu, imprimantes trouvées.

use crate::i18n::{num, t, tp};
use kabel_core::fields::{element_texts, field_keys};
use kabel_core::formats::{flag_parts, flag_geometry, formats, FlagParts};
use kabel_core::i18n::Lang;
use kabel_core::render::mirror_element;
use kabel_core::series::{Token, TokenKind};
use kabel_core::types::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

// ---------------------------------------------------------------------------------------------------------------
// Réglages (IndexedDB « kabel », magasin « settings », clé « settings ») — même objet que kabel 1.x

/// Réglages de l'appareil. Les champs de kabel 1.x (`density`, `copies`, `task`, `zoom`, `currentId`) gardent leur
/// nom et leur type ; les ajouts de la 2.0 sont facultatifs ; un champ inconnu est conservé tel quel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Densité choisie (`null` = défaut du modèle d'imprimante).
    #[serde(default)]
    pub density: Option<f64>,
    #[serde(default = "one")]
    pub copies: f64,
    /// Tâche d'impression forcée (`""` = détectée).
    #[serde(default)]
    pub task: String,
    /// Échelle de l'aperçu de la vue Étiquette (points de l'étiquette → pixels : × 1 à × 4).
    #[serde(default = "two")]
    pub zoom: f64,
    #[serde(rename = "currentId", default = "first_builtin")]
    pub current_id: String,
    /// 2.0 : l'échelle a été choisie à la main (sinon : la plus grande qui tient dans la scène).
    #[serde(rename = "zoomManual", default, skip_serializing_if = "std::ops::Not::not")]
    pub zoom_manual: bool,
    /// 2.0 : échelle choisie à la main dans l'éditeur.
    #[serde(rename = "zoomEditor", default, skip_serializing_if = "Option::is_none")]
    pub zoom_editor: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn one() -> f64 {
    1.0
}
fn two() -> f64 {
    2.0
}
fn first_builtin() -> String {
    "builtin-serveur".into()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            density: None,
            copies: 1.0,
            task: String::new(),
            zoom: 2.0,
            current_id: first_builtin(),
            zoom_manual: false,
            zoom_editor: None,
            extra: Map::new(),
        }
    }
}

impl Settings {
    /// Lecture tolérante d'un objet enregistré (kabel 1.x ou 2.x) : valeur illisible = défaut.
    pub fn from_json(v: &Value) -> Settings {
        let mut s: Settings = serde_json::from_value(v.clone()).unwrap_or_default();
        s.copies = clamp_copies(s.copies);
        if !(1.0..=4.0).contains(&s.zoom) {
            s.zoom = 2.0;
        }
        s
    }

    pub fn copies(&self) -> u32 {
        clamp_copies(self.copies) as u32
    }
}

/// Exemplaires bornés 1 à 99 (valeur non numérique = 1).
pub fn clamp_copies(v: f64) -> f64 {
    if v.is_finite() {
        kabel_core::formats::js_round(v).clamp(1.0, 99.0)
    } else {
        1.0
    }
}

/// Valeurs saisies par modèle (clé « values » : `{ idModèle: { champ: valeur } }`), lecture tolérante.
pub fn values_from_json(v: &Value) -> std::collections::BTreeMap<String, Values> {
    let mut out = std::collections::BTreeMap::new();
    if let Some(o) = v.as_object() {
        for (id, vals) in o {
            if let Some(vo) = vals.as_object() {
                let m: Values = vo.iter().filter_map(|(k, x)| x.as_str().map(|s| (k.clone(), s.to_string()))).collect();
                out.insert(id.clone(), m);
            }
        }
    }
    out
}

/// Modèles enregistrés : ceux qui se lisent sont gardés, les autres sont comptés (affichés en avertissement).
pub fn templates_from_json(list: &[Value]) -> (Vec<Template>, usize) {
    let mut ok = Vec::new();
    let mut bad = 0;
    for v in list {
        match serde_json::from_value::<Template>(v.clone()) {
            Ok(mut t) => {
                t.builtin = None;
                ok.push(t);
            }
            Err(_) => bad += 1,
        }
    }
    (ok, bad)
}

/// Historique enregistré : entrées lisibles, plus récentes d'abord (identifiant décroissant), comme kabel 1.x.
pub fn history_from_json(list: &[Value]) -> (Vec<HistoryEntry>, usize) {
    let mut ok: Vec<HistoryEntry> = Vec::new();
    let mut bad = 0;
    for v in list {
        match serde_json::from_value::<HistoryEntry>(v.clone()) {
            Ok(e) => ok.push(e),
            Err(_) => bad += 1,
        }
    }
    ok.sort_by_key(|e| std::cmp::Reverse(e.id.unwrap_or(0)));
    (ok, bad)
}

/// Nombre maximal d'entrées gardées dans l'historique.
pub const HISTORY_MAX: usize = 500;

// ---------------------------------------------------------------------------------------------------------------
// Saisie

/// Nombre saisi (virgule ou point décimal) ; `None` si illisible.
pub fn parse_num(s: &str) -> Option<f64> {
    let v: f64 = s.trim().replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v)
}

/// Valeur suivante proposée dans « Jusqu'à » (01 → 02, a → b ; z et Z restent).
pub fn next_token_value(tok: &Token) -> String {
    match tok.kind {
        TokenKind::Digits => {
            let w = tok.value.chars().count();
            let n: u128 = tok.value.parse().unwrap_or(0);
            format!("{:0w$}", n.saturating_add(1), w = w)
        }
        TokenKind::Lower | TokenKind::Upper => {
            let c = tok.value.chars().next().unwrap_or('a');
            if c == 'z' || c == 'Z' {
                c.to_string()
            } else {
                char::from(c as u8 + 1).to_string()
            }
        }
    }
}

/// Exemple de lot pour la zone de texte vide (en-tête des clés, une ligne d'exemple, une ligne avec plage sur le
/// premier champ dont l'exemple finit par un nombre).
pub fn batch_sample(t: &Template) -> String {
    if t.fields.is_empty() {
        return String::new();
    }
    let ex = |f: &FieldDef| f.example.clone().filter(|e| !e.is_empty()).unwrap_or_else(|| f.key.clone());
    let row: Vec<String> = t.fields.iter().map(ex).collect();
    let mut out = format!("{}\n{}", t.fields.iter().map(|f| f.key.as_str()).collect::<Vec<_>>().join(";"), row.join(";"));
    if let Some(i) = row.iter().position(|v| v.ends_with(|c: char| c.is_ascii_digit())) {
        let v = &row[i];
        let digits = v.chars().rev().take_while(char::is_ascii_digit).count();
        let (head, num) = v.split_at(v.len() - digits);
        if let Ok(n) = num.parse::<u64>() {
            let end = format!("{:0w$}", n + 3, w = num.len());
            let mut r2 = row.clone();
            r2[i] = format!("{head}{num}-{end}");
            out.push('\n');
            out.push_str(&r2.join(";"));
        }
    }
    out
}

/// Aperçu d'une série : « a, b, c … z » (3 premières valeurs, puis la dernière).
pub fn series_preview(vals: &[String]) -> String {
    let n = vals.len();
    let head = vals.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    match n {
        0..=3 => head,
        4 => format!("{head}, {}", vals[3]),
        _ => format!("{head} … {}", vals[n - 1]),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Versions (mises à jour) : `kabel_core::maj` (SemVer 2.0, release GitHub contrôlée, SHA256SUMS).

pub use kabel_core::maj::{parse_release, plus_recente, Release};

// ---------------------------------------------------------------------------------------------------------------
// Formats et modèles

pub fn is_u11(size: &LabelSize) -> bool {
    size.kind == SizeKind::Flag && size.flag_layout == Some(FlagLayout::U11)
}

/// Identifiant du format préréglé correspondant (ou « custom »).
pub fn preset_id(size: &LabelSize) -> &'static str {
    for f in formats(Lang::Fr) {
        let s = f.size;
        if s.width_mm == size.width_mm && s.length_mm == size.length_mm && s.kind == size.kind && s.flag_layout == size.flag_layout {
            return f.id;
        }
    }
    "custom"
}

/// Badge de format : « 12 × 40 mm » ou « U11 · 12,5 × 109 mm ».
pub fn size_badge(size: &LabelSize) -> String {
    let dims = format!("{} × {} mm", num(size.width_mm), num(size.length_mm));
    if is_u11(size) {
        format!("U11 · {dims}")
    } else {
        dims
    }
}

/// Résumé du format dans l'en-tête du panneau Format de l'éditeur.
pub fn size_summary(size: &LabelSize) -> String {
    let mut parts = vec![size_badge(size)];
    if size.kind == SizeKind::Flag {
        if is_u11(size) {
            parts.push(if size.tail_first == Some(true) { t("queue en premier") } else { t("queue en dernier") });
            parts.push(if size.flag_b_mirror != Some(false) { t("face 2 en miroir") } else { t("sans miroir") });
        } else {
            parts.push(tp("zone enroulée {n} mm", &[("n", num(flag_geometry(size).wrap_mm))]));
            parts.push(if size.flag_b_mirror != Some(false) { t("drapeau B en miroir") } else { t("drapeaux identiques") });
        }
    }
    parts.join(" · ")
}

/// Libellé d'un modèle dans les listes : « Serveur — 12 × 40 mm ».
pub fn template_option(t: &Template) -> String {
    format!("{} — {} × {} mm", t.name, num(t.size.width_mm), num(t.size.length_mm))
}

/// Disque de couleur et icône d'une carte de modèle (d'après son premier élément marquant).
pub fn template_disc(t: &Template) -> (&'static str, &'static str) {
    if t.size.kind == SizeKind::Flag {
        return ("violet", "arrow");
    }
    for el in &t.elements {
        match el {
            LabelElement::Barcode(_) => return ("", "barcode"),
            LabelElement::Icon(i) if i.icon == IconName::Eclair => return ("orange", "sparkle"),
            LabelElement::Icon(_) => return ("green", "label"),
            LabelElement::Qr(_) => return ("", "shape"),
            _ => {}
        }
    }
    ("magenta", "text")
}

// ---------------------------------------------------------------------------------------------------------------
// Éléments (éditeur)

/// Boîte englobante (mm) d'un élément, dans les coordonnées de sa zone : (x, y, largeur, hauteur).
pub fn bbox(el: &LabelElement) -> (f64, f64, f64, f64) {
    match el {
        LabelElement::Qr(e) => (e.x, e.y, e.size, e.size),
        LabelElement::Icon(e) => (e.x, e.y, e.size, e.size),
        LabelElement::Line(e) => {
            let w = (e.x2 - e.x1).abs();
            let h = (e.y2 - e.y1).abs();
            (e.x1.min(e.x2), e.y1.min(e.y2) - e.t / 2.0, if w > 0.0 { w } else { e.t }, if h > 0.0 { h } else { e.t })
        }
        LabelElement::Text(e) => (e.x, e.y, e.w, e.h),
        LabelElement::Barcode(e) => (e.x, e.y, e.w, e.h),
        LabelElement::Frame(e) => (e.x, e.y, e.w, e.h),
        LabelElement::Arrow(e) => (e.x, e.y, e.w, e.h),
    }
}

fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Déplace un élément (mm), coordonnées arrondies au dixième.
pub fn move_by(el: &LabelElement, dx: f64, dy: f64) -> LabelElement {
    let mut el = el.clone();
    match &mut el {
        LabelElement::Line(e) => {
            e.x1 = r1(e.x1 + dx);
            e.x2 = r1(e.x2 + dx);
            e.y1 = r1(e.y1 + dy);
            e.y2 = r1(e.y2 + dy);
        }
        LabelElement::Text(e) => (e.x, e.y) = (r1(e.x + dx), r1(e.y + dy)),
        LabelElement::Qr(e) => (e.x, e.y) = (r1(e.x + dx), r1(e.y + dy)),
        LabelElement::Barcode(e) => (e.x, e.y) = (r1(e.x + dx), r1(e.y + dy)),
        LabelElement::Frame(e) => (e.x, e.y) = (r1(e.x + dx), r1(e.y + dy)),
        LabelElement::Icon(e) => (e.x, e.y) = (r1(e.x + dx), r1(e.y + dy)),
        LabelElement::Arrow(e) => (e.x, e.y) = (r1(e.x + dx), r1(e.y + dy)),
    }
    el
}

/// Étiquette U11 : un élément ne peut pas déborder de sa face (la queue ne s'imprime pas, l'autre face est le
/// miroir). Renvoie l'élément ramené dans la face et vrai s'il a fallu le déplacer.
pub fn clamp_to_face(el: &LabelElement, face_w: f64, face_h: f64) -> (LabelElement, bool) {
    let (x, y, w, h) = bbox(el);
    let mut dx = 0.0;
    if x + w > face_w {
        dx = face_w - (x + w);
    }
    if x + dx < 0.0 {
        dx = -x;
    }
    let mut dy = 0.0;
    if y + h > face_h {
        dy = face_h - (y + h);
    }
    if y + dy < 0.0 {
        dy = -y;
    }
    if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
        return (el.clone(), false);
    }
    (move_by(el, dx, dy), true)
}

/// Types d'éléments, dans l'ordre de la liste d'ajout.
pub const ELEMENT_TYPES: [&str; 7] = ["text", "qr", "barcode", "line", "frame", "icon", "arrow"];

/// Libellé (français, à traduire) d'un type d'élément.
pub fn type_label(ty: &str) -> &'static str {
    match ty {
        "text" => "Texte",
        "qr" => "QR code",
        "barcode" => "Code-barres 128",
        "line" => "Ligne",
        "frame" => "Cadre",
        "icon" => "Icône",
        _ => "Flèche",
    }
}

/// Icône de l'interface pour un type d'élément.
pub fn type_icon(ty: &str) -> &'static str {
    match ty {
        "text" => "text",
        "qr" => "qr",
        "barcode" => "barcode",
        "line" => "line",
        "frame" => "frame",
        "icon" => "shape",
        _ => "arrow",
    }
}

/// Nouvel élément d'un type, posé dans une zone de `w` × `h` mm (mêmes valeurs que kabel 1.x).
pub fn new_element(ty: &str, w: f64, h: f64, id: String, field: &str) -> LabelElement {
    let var = format!("{{{{{field}}}}}");
    match ty {
        "text" => LabelElement::Text(TextElement {
            id,
            zone: None,
            x: 0.5,
            y: 0.5,
            w: 20f64.min(w - 1.0),
            h: 4f64.min(h - 1.0),
            text: var,
            align: Align::Left,
            bold: false,
            invert: None,
            max_size: None,
            group: None,
        }),
        "qr" => LabelElement::Qr(QrElement { id, zone: None, x: 0.5, y: 0.5, size: 10f64.min(h - 1.0), value: var }),
        "barcode" => LabelElement::Barcode(BarcodeElement { id, zone: None, x: 0.5, y: 0.5, w: 30f64.min(w - 1.0), h: 5f64.min(h - 1.0), value: var }),
        "line" => LabelElement::Line(LineElement { id, zone: None, x1: 0.5, y1: h / 2.0, x2: w - 0.5, y2: h / 2.0, t: 0.25 }),
        "frame" => LabelElement::Frame(FrameElement { id, zone: None, x: 0.2, y: 0.2, w: w - 0.4, h: h - 0.4, t: 0.25, r: Some(0.8) }),
        "icon" => LabelElement::Icon(IconElement { id, zone: None, x: 0.5, y: 0.5, size: 5f64.min(h - 1.0), icon: IconName::Serveur }),
        _ => LabelElement::Arrow(ArrowElement { id, zone: None, x: 0.5, y: h / 2.0 - 2.5, w: 5.0, h: 5.0, dir: ArrowDir::Right }),
    }
}

/// Copie d'un élément avec un autre identifiant.
pub fn with_id(el: &LabelElement, id: String) -> LabelElement {
    let mut v = serde_json::to_value(el).expect("élément sérialisable");
    v["id"] = Value::String(id);
    serde_json::from_value(v).expect("élément")
}

/// Change la zone d'un élément (étiquette drapeau à zone enroulée).
pub fn with_zone(el: &LabelElement, zone: Option<Zone>) -> LabelElement {
    let mut v = serde_json::to_value(el).expect("élément sérialisable");
    match zone {
        Some(z) => v["zone"] = serde_json::to_value(z).expect("zone"),
        None => {
            if let Some(o) = v.as_object_mut() {
                o.remove("zone");
            }
        }
    }
    serde_json::from_value(v).expect("élément")
}

/// Propriété numérique d'un élément (`x`, `w`, `size`, `t`, `r`, `maxSize`…).
pub fn num_prop(el: &LabelElement, key: &str) -> Option<f64> {
    serde_json::to_value(el).ok()?.get(key)?.as_f64()
}

/// Change une propriété d'un élément (valeur JSON) ; `Value::Null` retire une propriété facultative.
pub fn set_prop(el: &LabelElement, key: &str, value: Value) -> LabelElement {
    let mut v = serde_json::to_value(el).expect("élément sérialisable");
    if let Some(o) = v.as_object_mut() {
        if value.is_null() {
            o.remove(key);
        } else {
            o.insert(key.to_string(), value);
        }
    }
    serde_json::from_value(v.clone()).unwrap_or_else(|_| el.clone())
}

/// Résumé d'un élément dans la liste de l'éditeur : (type, détail).
pub fn element_summary(el: &LabelElement, lang: Lang) -> (String, String) {
    let ty = t(type_label(el.type_name()));
    let detail = match el {
        LabelElement::Text(e) => e.text.replace('\n', " ⏎ "),
        LabelElement::Qr(e) => e.value.clone(),
        LabelElement::Barcode(e) => e.value.clone(),
        LabelElement::Icon(e) => kabel_core::icons::icon_label(e.icon, lang).to_string(),
        LabelElement::Arrow(e) => match e.dir {
            ArrowDir::Right => t("vers la droite"),
            ArrowDir::Left => t("vers la gauche"),
            ArrowDir::Up => t("vers le haut"),
            ArrowDir::Down => t("vers le bas"),
        },
        LabelElement::Line(e) => format!("{} mm", num(((e.x2 - e.x1).powi(2) + (e.y2 - e.y1).powi(2)).sqrt())),
        LabelElement::Frame(e) => format!("{} × {} mm", num(e.w), num(e.h)),
    };
    (ty, detail)
}

/// Clé du premier champ variable de l'élément ([`None`] s'il n'en a pas).
pub fn first_field(el: &LabelElement) -> Option<String> {
    element_texts(el).into_iter().flat_map(field_keys).next()
}

// ---------------------------------------------------------------------------------------------------------------
// Placements (étiquette simple, drapeau) et repérage sur l'aperçu

/// Une zone du modèle posée sur l'étiquette : décalage x (mm), largeur (mm), miroir.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub ox: f64,
    pub zone_w: f64,
    pub mirror: bool,
}

/// Où se dessinent les éléments d'une zone (mêmes règles que le rendu du cœur).
pub fn placements(size: &LabelSize, zone: Zone) -> Vec<Placement> {
    if size.kind != SizeKind::Flag {
        return if zone == Zone::Wrap { Vec::new() } else { vec![Placement { ox: 0.0, zone_w: size.length_mm, mirror: false }] };
    }
    let p: FlagParts = flag_parts(size);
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

fn zone_of(el: &LabelElement) -> Zone {
    el.zone().unwrap_or(Zone::Face)
}

/// Élément touché sur l'aperçu (`x`, `y` en mm sur l'étiquette entière), du dessus vers le dessous.
/// `only` limite la recherche à une zone (éditeur). Renvoie l'indice de l'élément et vrai s'il a été touché sur
/// une face en miroir.
pub fn hit_element(t: &Template, x: f64, y: f64, only: Option<Zone>, margin: f64, filter: impl Fn(&LabelElement) -> bool) -> Option<(usize, bool)> {
    for (i, el) in t.elements.iter().enumerate().rev() {
        let zone = zone_of(el);
        if only.is_some_and(|z| z != zone.editing()) || !filter(el) {
            continue;
        }
        for p in placements(&t.size, zone) {
            let placed = if p.mirror { mirror_element(el, p.zone_w) } else { el.clone() };
            let (bx, by, bw, bh) = bbox(&placed);
            let bx = bx + p.ox;
            if x >= bx - margin && x <= bx + bw + margin && y >= by - margin && y <= by + bh + margin {
                return Some((i, p.mirror));
            }
        }
    }
    None
}

/// Champ à saisir quand on touche l'aperçu de la vue Étiquette : texte, QR ou code-barres variable.
pub fn hit_field(t: &Template, x: f64, y: f64) -> Option<String> {
    let has_field = |el: &LabelElement| first_field(el).is_some();
    hit_element(t, x, y, None, 0.0, has_field).and_then(|(i, _)| first_field(&t.elements[i]))
}

/// Zones d'un drapeau U11 dans l'aperçu (mm) : (faces début, faces fin, queue début, queue fin).
pub fn u11_spans(size: &LabelSize) -> (f64, f64, f64, f64) {
    let p = flag_parts(size);
    (0.0, 2.0 * p.face_mm, p.wrap_x, p.wrap_x + p.wrap_mm)
}

/// Largeur de la queue U11 (mm), centrée sur la hauteur de l'étiquette.
pub const U11_TAIL_WIDTH_MM: f64 = 7.0;

// ---------------------------------------------------------------------------------------------------------------
// Imprimantes (appli installée : liste de la recherche Bluetooth)

/// Service et caractéristique série des Niimbot (niimbluelib ; D110 relevée par NiimBlue).
pub const NIIMBOT_SERVICE: &str = "e7810a71-73ae-499d-8c15-faa9aef0c3f2";
pub const NIIMBOT_CHARACTERISTIC: &str = "bef8d6c9-9c21-4c9e-b632-bd58c1009f9f";

/// Imprimante trouvée par la recherche.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundPrinter {
    pub address: String,
    pub name: String,
    pub rssi: i32,
}

/// Une imprimante probable : annonce le service Niimbot, ou nom qui commence comme un modèle connu (« D110-… »),
/// ou par la première lettre d'un modèle suivie d'un chiffre (comme le filtre de niimbluelib) — comme kabel 1.x.
pub fn is_niimbot_candidate(name: &str, services: &[String]) -> bool {
    if services.iter().any(|s| s.eq_ignore_ascii_case(NIIMBOT_SERVICE)) {
        return true;
    }
    let n = name.trim();
    if n.is_empty() {
        return false;
    }
    let up = n.to_uppercase();
    let models = kabel_core::niimbot::models::all_models();
    if models.iter().any(|m| up.starts_with(&m.model.to_uppercase())) {
        return true;
    }
    let first = up.chars().next().unwrap_or(' ');
    models.iter().any(|m| m.model.to_uppercase().starts_with(first)) && n.chars().any(|c| c.is_ascii_digit())
}

/// Tri de la liste : dernière imprimante utilisée en tête, puis signal décroissant.
pub fn sort_printers(list: &mut [FoundPrinter], last: Option<&str>) {
    list.sort_by(|a, b| {
        let la = Some(a.address.as_str()) == last;
        let lb = Some(b.address.as_str()) == last;
        lb.cmp(&la).then(b.rssi.cmp(&a.rssi))
    });
}

/// Barres de signal (1 à 4) : ≥ −60 dBm = 4, ≥ −70 = 3, ≥ −80 = 2, sinon 1.
pub fn signal_bars(rssi: i32) -> u8 {
    match rssi {
        r if r >= -60 => 4,
        r if r >= -70 => 3,
        r if r >= -80 => 2,
        _ => 1,
    }
}

/// Préfixes de nom des modèles connus (filtre de la fenêtre Bluetooth du navigateur, comme niimbluelib).
pub fn name_prefixes() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in kabel_core::niimbot::models::all_models() {
        let p = m.model.chars().next().map(|c| c.to_ascii_uppercase().to_string()).unwrap_or_default();
        if !p.is_empty() && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Échelle d'aperçu par défaut : la plus grande (1 à `max`) dont la largeur tient dans `avail` pixels.
pub fn fit_zoom(label_px: u32, avail: f64, max: u8) -> u8 {
    let mut z = max.max(1);
    while z > 1 && f64::from(label_px) * f64::from(z) > avail {
        z -= 1;
    }
    z
}

#[cfg(test)]
mod tests {
    use super::*;
    use kabel_core::formats::format_size;
    use kabel_core::series::token_at;
    use kabel_core::templates::builtin_templates;

    #[test]
    fn reglages_v1() {
        let v: Value = serde_json::from_str(r#"{"density":null,"copies":3,"task":"","zoom":2,"currentId":"abc"}"#).unwrap();
        let s = Settings::from_json(&v);
        assert_eq!((s.density, s.copies(), s.zoom, s.current_id.as_str(), s.zoom_manual), (None, 3, 2.0, "abc", false));
        let back = serde_json::to_value(&s).unwrap();
        let keys: Vec<&String> = back.as_object().unwrap().keys().collect();
        assert_eq!(keys, v.as_object().unwrap().keys().collect::<Vec<_>>(), "mêmes clés qu'en 1.x, aucun ajout tant que rien n'est réglé");
        assert_eq!(back["copies"].as_f64(), Some(3.0));
        assert_eq!(Settings::from_json(&back), s);
        let v2: Value = serde_json::from_str(r#"{"density":3,"copies":250,"zoom":9,"autre":"x"}"#).unwrap();
        let s2 = Settings::from_json(&v2);
        assert_eq!((s2.density, s2.copies(), s2.zoom, s2.current_id.as_str()), (Some(3.0), 99, 2.0, "builtin-serveur"));
        assert_eq!(serde_json::to_value(&s2).unwrap()["autre"], "x");
        assert_eq!(Settings::from_json(&Value::Null), Settings::default());
    }

    #[test]
    fn valeurs_modeles_historique_v1() {
        let vals: Value = serde_json::from_str(r#"{"builtin-serveur":{"hostname":"esx-02","ip":"10.0.0.12"},"x":3}"#).unwrap();
        let m = values_from_json(&vals);
        assert_eq!(m["builtin-serveur"]["hostname"], "esx-02");
        assert!(!m.contains_key("x"));
        // modèle personnel tel que kabel 1.2.0 l'enregistre (ancien drapeau sans flagLayout)
        let tpl: Value = serde_json::from_str(
            r#"{"schema":"kabel/1","id":"u-1","name":"Mon drapeau","size":{"widthMm":12.5,"lengthMm":109,"kind":"flag","wrapMm":35,"flagBMirror":true},
            "fields":[{"key":"a","label":"A","example":"sw-01"}],"elements":[{"id":"t1","type":"text","x":1,"y":1,"w":20,"h":4,"text":"{{a}}","align":"left","bold":true,"zone":"face"}]}"#,
        )
        .unwrap();
        let (list, bad) = templates_from_json(&[tpl.clone(), serde_json::json!({"id": 3})]);
        assert_eq!((list.len(), bad), (1, 1));
        assert_eq!(list[0].size.flag_layout, None);
        assert_eq!(preset_id(&list[0].size), "12.5x109");
        let h1 = serde_json::json!({"id": 4, "date": "2026-12-20T10:00:00.000Z", "templateName": "Mon drapeau", "template": tpl, "rows": [{"a": "x"}], "copies": 2, "density": 2, "printer": "D110", "thumb": "data:image/png;base64,AA"});
        let h2 = serde_json::json!({"id": 9, "date": "2026-12-20T11:00:00.000Z", "templateName": "Mon drapeau", "template": h1["template"], "rows": [{"a": "y"}], "copies": 1, "density": 3});
        let (hist, bad) = history_from_json(&[h1, h2]);
        assert_eq!((hist.len(), bad, hist[0].id, hist[1].printer.as_deref()), (2, 0, Some(9), Some("D110")));
    }

    #[test]
    fn saisie_et_series() {
        assert_eq!(parse_num("12,5"), Some(12.5));
        assert_eq!(parse_num(" 3 "), Some(3.0));
        assert_eq!(parse_num("x"), None);
        let tok = token_at("srv-app-01", 9).unwrap();
        assert_eq!(next_token_value(&tok), "02");
        let tok = token_at("esx-01a", 7).unwrap();
        assert_eq!(next_token_value(&tok), "b");
        let tok = token_at("voie-Z", 6).unwrap();
        assert_eq!(next_token_value(&tok), "Z");
        let v: Vec<String> = (1..=12).map(|i| format!("p{i}")).collect();
        assert_eq!(series_preview(&v), "p1, p2, p3 … p12");
        assert_eq!(series_preview(&v[..4]), "p1, p2, p3, p4");
        assert_eq!(series_preview(&v[..2]), "p1, p2");
    }

    #[test]
    fn elements_et_reperage() {
        let list = builtin_templates(Lang::Fr);
        let serveur = &list[0];
        // le texte « hostname » est à x 12..39,6 mm, y 0,3..4,9 mm
        assert_eq!(hit_field(serveur, 20.0, 2.0).as_deref(), Some("hostname"));
        assert_eq!(hit_field(serveur, 20.0, 10.5).as_deref(), Some("serial"));
        assert_eq!(hit_field(serveur, 5.0, 5.0).as_deref(), Some("hostname"), "QR : premier champ");
        let drapeau = list.iter().find(|t| t.id == "builtin-drapeau").unwrap();
        assert!(is_u11(&drapeau.size));
        // une extrémité par face : « ici » sur la face 1 (x 5..36 mm), « va vers » sur la face 2 (37 + 1..32 mm) ;
        // équipement ligne du haut, port ligne du bas
        assert_eq!(hit_field(drapeau, 10.0, 3.0).as_deref(), Some("a_equip"));
        assert_eq!(hit_field(drapeau, 20.0, 9.0).as_deref(), Some("a_port"));
        assert_eq!(hit_field(drapeau, 45.0, 3.0).as_deref(), Some("b_equip"));
        assert_eq!(hit_field(drapeau, 45.0, 9.0).as_deref(), Some("b_port"));
        assert_eq!(hit_field(drapeau, 90.0, 6.0), None, "queue : rien");
        assert_eq!(placements(&drapeau.size, Zone::Face1), vec![Placement { ox: 0.0, zone_w: 37.0, mirror: false }]);
        assert_eq!(placements(&drapeau.size, Zone::Face2), vec![Placement { ox: 37.0, zone_w: 37.0, mirror: false }]);
        // l'éditeur (zone « faces ») voit les éléments de la face 1 et de la face 2
        assert!(hit_element(drapeau, 45.0, 3.0, Some(Zone::Face), 0.0, |_| true).is_some());
        let (i, mirrored) = hit_element(drapeau, 10.0, 3.0, Some(Zone::Face), 0.0, |_| true).unwrap();
        assert!(!mirrored);
        assert_eq!(drapeau.elements[i].id(), "a_eq");
        // bornage dans la face (U11)
        let el = new_element("text", 37.0, 12.5, "n1".into(), "texte");
        let moved = move_by(&el, 30.0, 0.0);
        let (back, changed) = clamp_to_face(&moved, 37.0, 12.5);
        assert!(changed);
        assert_eq!(bbox(&back).0 + bbox(&back).2, 37.0);
        assert_eq!(num_prop(&el, "w"), Some(20.0));
        let el2 = set_prop(&el, "maxSize", serde_json::json!(3.5));
        assert_eq!(num_prop(&el2, "maxSize"), Some(3.5));
        assert_eq!(num_prop(&set_prop(&el2, "maxSize", Value::Null), "maxSize"), None);
        assert_eq!(first_field(&el).as_deref(), Some("texte"));
        assert_eq!(with_id(&el, "z".into()).id(), "z");
        assert_eq!(with_zone(&el, Some(Zone::Wrap)).zone(), Some(Zone::Wrap));
        for ty in ELEMENT_TYPES {
            assert_eq!(new_element(ty, 40.0, 12.0, "x".into(), "f").type_name(), ty);
        }
    }

    #[test]
    fn formats_et_imprimantes() {
        let u11 = format_size("u11").unwrap();
        assert_eq!(preset_id(&u11), "u11");
        assert_eq!(u11_spans(&u11), (0.0, 74.0, 74.0, 109.0));
        assert_eq!(placements(&u11, Zone::Wrap), Vec::new());
        assert_eq!(fit_zoom(320, 700.0, 4), 2);
        assert_eq!(fit_zoom(872, 300.0, 3), 1);
        assert!(is_niimbot_candidate("D110-A1B2", &[]));
        assert!(is_niimbot_candidate("", &[NIIMBOT_SERVICE.to_uppercase()]));
        assert!(!is_niimbot_candidate("Casque", &[]));
        let mut l = vec![
            FoundPrinter { address: "a".into(), name: "D110-1".into(), rssi: -50 },
            FoundPrinter { address: "b".into(), name: "D110-2".into(), rssi: -80 },
        ];
        sort_printers(&mut l, Some("b"));
        assert_eq!(l[0].address, "b");
        assert_eq!((signal_bars(-58), signal_bars(-81), signal_bars(-70)), (4, 1, 3));
        assert!(name_prefixes().contains(&"D".to_string()));
    }

    #[test]
    fn exemple_de_lot() {
        let t: Template = serde_json::from_str(r#"{"schema":"kabel/1","id":"p","name":"P","size":{"widthMm":12,"lengthMm":40,"kind":"rect"},
            "fields":[{"key":"switch","label":"S","example":"sw-core-01"},{"key":"port","label":"P","example":"Gi1/0/1"}],"elements":[]}"#).unwrap();
        assert_eq!(batch_sample(&t), "switch;port\nsw-core-01;Gi1/0/1\nsw-core-01-04;Gi1/0/1");
    }

}
