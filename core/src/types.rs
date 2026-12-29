// SPDX-License-Identifier: AGPL-3.0-or-later
//! Modèle de données de kabel (portage de `src/types.ts`), sérialisé au format JSON `kabel/1`.
//!
//! Toutes les cotes sont en millimètres, origine en haut à gauche de l'étiquette posée « à plat » :
//! x = longueur (sens du rouleau, sens d'avance du papier), y = largeur (travers de la tête d'impression).
//! Une étiquette 12x40 mesure donc 40 mm en x et 12 mm en y.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Valeurs des champs `{{clé}}` d'une étiquette.
pub type Values = BTreeMap<String, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Pour une étiquette drapeau : « face » = dessiné sur les deux drapeaux (la seconde en miroir si `flagBMirror`),
/// « face1 » / « face2 » = sur une seule face (première / seconde le long de l'étiquette, sans miroir),
/// « wrap » = zone enroulée. Étiquette simple : tout sauf « wrap » = l'étiquette entière.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zone {
    #[default]
    Face,
    Wrap,
    Face1,
    Face2,
}

impl Zone {
    /// Zone d'édition : « face1 » et « face2 » s'éditent avec les faces.
    pub fn editing(self) -> Zone {
        match self {
            Zone::Wrap => Zone::Wrap,
            _ => Zone::Face,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrowDir {
    Right,
    Left,
    /// Haut / bas : flèches dans le sens du câble sur un drapeau (demande du 2026-12-20 : « Le sens des flèches haut et
    /// bas pas droit et gauche sur l'étiquette »).
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconName {
    Serveur,
    Switch,
    Cable,
    Eclair,
    Prise,
    Attention,
    Reseau,
    Baie,
}

/// Texte à taille ajustée automatiquement dans son cadre ; `\n` = retour à la ligne ; `{{champ}}` remplacé.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextElement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    pub align: Align,
    pub bold: bool,
    /// Texte blanc sur fond noir (mise en évidence : VLAN, voie A/B…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invert: Option<bool>,
    /// Hauteur de police maximale en mm (défaut : hauteur du cadre).
    #[serde(default, rename = "maxSize", skip_serializing_if = "Option::is_none")]
    pub max_size: Option<f64>,
    /// Groupe d'alignement : les textes du même groupe sont tracés à la même taille (la plus petite qui tient dans
    /// chacun), pour rester alignés d'une face à l'autre (demande du 2026-12-20 : « Réimprimer tous aligné ensemble »).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QrElement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarcodeElement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LineElement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    /// Épaisseur en mm.
    pub t: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameElement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub t: f64,
    /// Rayon des coins en mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IconElement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub icon: IconName,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArrowElement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub dir: ArrowDir,
}

/// Élément d'un modèle (champ JSON `type` : text, qr, barcode, line, frame, icon, arrow).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum LabelElement {
    Text(TextElement),
    Qr(QrElement),
    Barcode(BarcodeElement),
    Line(LineElement),
    Frame(FrameElement),
    Icon(IconElement),
    Arrow(ArrowElement),
}

impl LabelElement {
    /// Identifiant stable (sélection dans l'éditeur).
    pub fn id(&self) -> &str {
        match self {
            LabelElement::Text(e) => &e.id,
            LabelElement::Qr(e) => &e.id,
            LabelElement::Barcode(e) => &e.id,
            LabelElement::Line(e) => &e.id,
            LabelElement::Frame(e) => &e.id,
            LabelElement::Icon(e) => &e.id,
            LabelElement::Arrow(e) => &e.id,
        }
    }

    pub fn zone(&self) -> Option<Zone> {
        match self {
            LabelElement::Text(e) => e.zone,
            LabelElement::Qr(e) => e.zone,
            LabelElement::Barcode(e) => e.zone,
            LabelElement::Line(e) => e.zone,
            LabelElement::Frame(e) => e.zone,
            LabelElement::Icon(e) => e.zone,
            LabelElement::Arrow(e) => e.zone,
        }
    }

    /// Nom du type tel qu'écrit dans le JSON.
    pub fn type_name(&self) -> &'static str {
        match self {
            LabelElement::Text(_) => "text",
            LabelElement::Qr(_) => "qr",
            LabelElement::Barcode(_) => "barcode",
            LabelElement::Line(_) => "line",
            LabelElement::Frame(_) => "frame",
            LabelElement::Icon(_) => "icon",
            LabelElement::Arrow(_) => "arrow",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SizeKind {
    /// Étiquette simple.
    #[default]
    Rect,
    /// Câble drapeau : drapeau A + zone enroulée + drapeau B.
    Flag,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabelSize {
    /// Largeur du rouleau (travers de la tête), en mm.
    #[serde(rename = "widthMm")]
    pub width_mm: f64,
    /// Longueur de l'étiquette (sens du rouleau), en mm.
    #[serde(rename = "lengthMm")]
    pub length_mm: f64,
    pub kind: SizeKind,
    /// Longueur de la zone enroulée autour du câble (drapeau uniquement).
    #[serde(default, rename = "wrapMm", skip_serializing_if = "Option::is_none")]
    pub wrap_mm: Option<f64>,
    /// Drapeau B = disposition du drapeau A en miroir horizontal (défaut : oui) : positions inversées
    /// gauche/droite, flèches de sens opposé, texte lui-même à l'endroit. Les deux drapeaux sont imprimés dans
    /// le même sens (l'étiquette se replie sur elle-même autour du câble).
    #[serde(default, rename = "flagBMirror", skip_serializing_if = "Option::is_none")]
    pub flag_b_mirror: Option<bool>,
    /// Disposition d'une étiquette drapeau (absente = `split`, l'ancien format de kabel, pour les modèles déjà
    /// enregistrés).
    #[serde(default, rename = "flagLayout", skip_serializing_if = "Option::is_none")]
    pub flag_layout: Option<FlagLayout>,
    /// Étiquette drapeau U11 : la queue sort en premier de l'imprimante → image envoyée tournée de 180°
    /// (défaut : non, queue en dernier comme sur le visuel Niimbot).
    #[serde(default, rename = "tailFirst", skip_serializing_if = "Option::is_none")]
    pub tail_first: Option<bool>,
}

/// Disposition des parties d'une étiquette drapeau, dans le sens de la longueur.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlagLayout {
    /// Ancien format de kabel : drapeau A | zone enroulée (imprimée) | drapeau B.
    #[default]
    #[serde(rename = "split")]
    Split,
    /// Étiquette Niimbot **U11** (12,5 × 109 mm, U12 à U15 = autres couleurs) : face 1 | face 2 | queue.
    /// La queue (7 mm de large) s'enroule autour du câble et ne s'imprime pas ; les faces se collent dos à dos.
    #[serde(rename = "u11")]
    U11,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldDef {
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
}

/// Schéma JSON des modèles.
pub const SCHEMA: &str = "kabel/1";
/// Ancien schéma (fichiers exportés avant le renommage en kabel, 2026-12-20), accepté en lecture.
pub const SCHEMA_KETIQUETTE: &str = "ketiquette/1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub schema: String,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<bool>,
    pub size: LabelSize,
    pub fields: Vec<FieldDef>,
    pub elements: Vec<LabelElement>,
}

/// Entrée de l'historique des impressions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    pub date: String,
    pub template_name: String,
    /// Copie figée du modèle au moment de l'impression (réimpression identique).
    pub template: Template,
    pub rows: Vec<Values>,
    pub copies: u32,
    pub density: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printer: Option<String>,
    /// Miniature PNG (data URL) de la première étiquette.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
}
