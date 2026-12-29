// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icônes vectorielles maison (portage de `src/icons.ts`), dessinées sur une grille 24 × 24
//! (tracés SVG : `stroke` = contour d'épaisseur 2, `fill` = plein).

use crate::i18n::{translate, Lang};
use crate::types::IconName;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconDef {
    /// Libellé (clé française, à traduire avec [`icon_label`]).
    pub label: &'static str,
    pub stroke: Option<&'static str>,
    pub fill: Option<&'static str>,
}

/// Noms des icônes, dans l'ordre de `src/icons.ts`.
pub const ICON_NAMES: [IconName; 8] = [
    IconName::Serveur,
    IconName::Switch,
    IconName::Cable,
    IconName::Eclair,
    IconName::Prise,
    IconName::Attention,
    IconName::Reseau,
    IconName::Baie,
];

pub fn icon_def(name: IconName) -> IconDef {
    match name {
        IconName::Serveur => IconDef {
            label: "Serveur",
            stroke: Some("M3 3h18v7H3z M3 14h18v7H3z"),
            fill: Some("M6 5.5h2.5v2H6z M6 16.5h2.5v2H6z M12 6h6v1h-6z M12 17h6v1h-6z"),
        },
        IconName::Switch => IconDef {
            label: "Switch",
            stroke: Some("M2 7h20v10H2z"),
            fill: Some("M4.5 10h2.5v2.5H4.5z M8.5 10H11v2.5H8.5z M12.5 10H15v2.5h-2.5z M16.5 10H19v2.5h-2.5z"),
        },
        IconName::Cable => IconDef {
            label: "Câble RJ45",
            stroke: Some("M7 2h10v10H7z M10 12v10 M14 12v10"),
            fill: Some("M9 4h1.2v3.5H9z M11.4 4h1.2v3.5h-1.2z M13.8 4H15v3.5h-1.2z"),
        },
        IconName::Eclair => IconDef { label: "Alimentation", stroke: None, fill: Some("M13 1L3 14h7.5l-2 9L20 9.5h-7.5z") },
        IconName::Prise => IconDef { label: "Prise", stroke: Some("M6 8h12v4a6 6 0 0 1-12 0z M9 2.5v5.5 M15 2.5v5.5 M12 18v4"), fill: None },
        IconName::Attention => IconDef { label: "Attention", stroke: Some("M12 2.5L22.5 21h-21z M12 9v6"), fill: Some("M11 16.8h2v2h-2z") },
        IconName::Reseau => IconDef {
            label: "Réseau",
            stroke: Some("M9 2h6v5H9z M1.5 16h6v5h-6z M16.5 16h6v5h-6z M12 7v4.5 M4.5 16v-4.5h15V16"),
            fill: None,
        },
        IconName::Baie => IconDef {
            label: "Baie",
            stroke: Some("M5 1.5h14v21H5z"),
            fill: Some("M7.5 4h9v2h-9z M7.5 8h9v2h-9z M7.5 12h9v2h-9z M7.5 16h9v2h-9z"),
        },
    }
}

/// Libellé de l'icône dans la langue voulue.
pub fn icon_label(name: IconName, lang: Lang) -> &'static str {
    let def = icon_def(name);
    match lang {
        Lang::Fr => def.label,
        Lang::En => {
            // Le dictionnaire vit pour toute la durée du programme : la traduction est donc 'static.
            translate(Lang::En, def.label)
        }
    }
}

/// Nom JSON de l'icône (`serveur`, `switch`…).
pub fn icon_key(name: IconName) -> &'static str {
    match name {
        IconName::Serveur => "serveur",
        IconName::Switch => "switch",
        IconName::Cable => "cable",
        IconName::Eclair => "eclair",
        IconName::Prise => "prise",
        IconName::Attention => "attention",
        IconName::Reseau => "reseau",
        IconName::Baie => "baie",
    }
}
