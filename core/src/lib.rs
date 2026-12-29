// SPDX-License-Identifier: AGPL-3.0-or-later
//! # kabel-core
//!
//! Cœur métier de kabel (étiquettes serveurs / câbles pour Niimbot D110), en Rust pur : compile en natif et en
//! `wasm32-unknown-unknown`, sans dépendance système. Portage du TypeScript de `src/` :
//!
//! - [`types`], [`templates`], [`formats`], [`fields`], [`series`], [`icons`], [`codes`] : modèles JSON `kabel/1`,
//!   formats d'étiquettes (dont U11), champs `{clé}`, lots CSV / plages / incréments, icônes, QR et Code128 ;
//! - [`render`] : rendu 1 bit à 8 points/mm (203 dpi), câble drapeau compris ;
//! - [`niimbot`] : paquets Niimbot et déroulés de connexion / impression D110 (machines à états, sans transport) ;
//! - [`i18n`] : interface FR/EN, même dictionnaire que `src/i18n.ts` ;
//! - [`kbak`] : fichier de sauvegarde de l'application `.kbak` v1 (tar + zstd chiffré AES-256-GCM, clé scrypt) ;
//! - [`maj`] : mise à jour (versions SemVer, release GitHub contrôlée, SHA256SUMS, notes de version).

#[cfg(not(target_arch = "wasm32"))]
pub mod appbackup;
pub mod codes;
pub mod fields;
pub mod formats;
pub mod i18n;
pub mod icons;
pub mod kbak;
pub mod maj;
pub mod niimbot;
pub mod render;
pub mod series;
pub mod templates;
pub mod types;

pub use i18n::{Lang, Msg};
pub use render::{pack_bits, print_image, print_image_d110, render_label, Bitmap, PackedBits, RenderResult};
pub use types::*;

/// Encode une étiquette rendue pour la D110 : bande imprimable puis rotation selon le sens d'impression du modèle.
pub fn encode_for_d110(full: &Bitmap, size: &LabelSize) -> niimbot::EncodedImage {
    niimbot::encode_image(&print_image_d110(full, size), niimbot::PrintDirection::Left)
}
