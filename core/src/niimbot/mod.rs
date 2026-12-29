// SPDX-License-Identifier: AGPL-3.0-or-later
//! Protocole des imprimantes Niimbot (D110), portage de `@mmote/niimbluelib` 0.50.0.
//!
//! Aucun transport ici : le crate fabrique les octets à écrire et analyse les octets reçus ; le frontend les
//! achemine (Web Bluetooth dans la PWA, plugin blec dans l'appli Tauri). Voir [`protocol`] pour la boucle.

pub mod encoder;
pub mod models;
mod models_table;
pub mod packet;
pub mod protocol;

pub use encoder::{encode_image, image_packets, EncodedImage};
pub use models::{find_print_task, model_by_id, model_by_name, ModelMeta, PrintDirection};
pub use packet::{parse_packet_bundle, Packet};
pub use protocol::{Action, Connector, PrintJob, PrintOptions, PrintPhase, PrintProgress, PrinterInfo, Request};

use std::fmt;

/// Erreur du protocole. `message` reprend le texte anglais de niimbluelib (affiché tel quel par kabel en TS) ;
/// `printer_error` = code d'erreur renvoyé par l'imprimante (0 = « Feature not supported »).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolError {
    pub message: String,
    pub printer_error: Option<u8>,
}

impl ProtocolError {
    pub fn new(message: impl Into<String>) -> ProtocolError {
        ProtocolError { message: message.into(), printer_error: None }
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ProtocolError {}
