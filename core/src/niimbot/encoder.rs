// SPDX-License-Identifier: AGPL-3.0-or-later
//! Encodage d'une image 1 bit en lignes d'impression (portage de `ImageEncoder.encode` et de
//! `PacketGenerator.writeImageDataSingleColor` de niimbluelib 0.50.0, couleur unique).

use super::models::PrintDirection;
use super::packet::{cmd, gen, u16_bytes, Packet};
use crate::render::Bitmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Pixels,
    Void,
    Check,
}

/// Groupe de lignes identiques consécutives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowData {
    pub kind: RowKind,
    pub row_number: u32,
    pub repeat: u32,
    /// Points noirs de la ligne (8 par octet, bit fort = première colonne) ; `None` pour une ligne vide.
    pub black: Option<Vec<u8>>,
    pub black_count: u32,
}

/// Image encodée : `cols` = largeur de tête (multiple de 8), `rows` = lignes dans le sens du rouleau.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedImage {
    pub cols: u32,
    pub rows: u32,
    pub rows_data: Vec<RowData>,
}

/// Encode une image en orientation de lecture. `Left` (D110) la tourne de 90° dans le sens horaire : la ligne
/// d'impression r est la colonne r de l'image, la colonne de tête c est la ligne `hauteur - 1 - c`.
pub fn encode_image(img: &Bitmap, direction: PrintDirection) -> EncodedImage {
    let (original_cols, rows) = match direction {
        PrintDirection::Left => (img.height, img.width),
        PrintDirection::Top => (img.width, img.height),
    };
    let cols = original_cols.div_ceil(8) * 8;
    let pixel = |col: u32, row: u32| -> bool {
        match direction {
            PrintDirection::Left => img.is_black(row, img.height - 1 - col),
            PrintDirection::Top => img.is_black(col, row),
        }
    };
    let mut rows_data: Vec<RowData> = Vec::new();
    for row in 0..rows {
        let mut black = vec![0u8; (cols / 8) as usize];
        let mut count = 0;
        for col in 0..original_cols {
            if pixel(col, row) {
                black[(col / 8) as usize] |= 1 << (7 - (col % 8));
                count += 1;
            }
        }
        let part = if count == 0 {
            RowData { kind: RowKind::Void, row_number: row, repeat: 1, black: None, black_count: 0 }
        } else {
            RowData { kind: RowKind::Pixels, row_number: row, repeat: 1, black: Some(black), black_count: count }
        };
        match rows_data.last_mut() {
            None => rows_data.push(part),
            Some(last) => {
                if last.kind == part.kind && last.black == part.black {
                    last.repeat += 1;
                } else {
                    rows_data.push(part);
                }
                if row % 200 == 199 {
                    rows_data.push(RowData { kind: RowKind::Check, row_number: row, repeat: 0, black: None, black_count: 0 });
                }
            }
        }
    }
    EncodedImage { cols, rows, rows_data }
}

/// Comptage des points noirs d'une ligne (`Utils.countPixelsForBitmapPacket`, mode « auto ») : par tiers de tête
/// si la ligne tient dans 3 × (tête / 8 / 3) octets, sinon total sur 2 octets petit-boutiste précédé de 0.
/// `printhead_px` = 0 si la largeur de tête est inconnue (mode total). Renvoie (total, 3 octets).
pub fn count_pixels(buf: &[u8], printhead_px: u32) -> (u32, [u8; 3]) {
    let chunk = (printhead_px / 8 / 3) as usize;
    let split = chunk > 0 && buf.len() <= chunk * 3;
    let mut total = 0u32;
    let mut parts = [0u32; 3];
    for (n, v) in buf.iter().enumerate() {
        for bit in 0..8 {
            if v & (1 << bit) != 0 {
                total += 1;
                if split {
                    let idx = n / chunk;
                    if idx <= 2 {
                        parts[idx] += 1;
                    }
                }
            }
        }
    }
    if split {
        (total, [parts[0] as u8, parts[1] as u8, parts[2] as u8])
    } else {
        let [hi, lo] = u16_bytes(total);
        (total, [0, lo, hi])
    }
}

/// Positions des points noirs, 2 octets gros-boutistes chacune (`ImageEncoder.indexPixels`).
pub fn index_pixels(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (byte, b) in data.iter().enumerate() {
        for bit in 0..8 {
            if b & (1 << (7 - bit)) != 0 {
                out.extend(u16_bytes((byte * 8 + bit) as u32));
            }
        }
    }
    out
}

/// Ligne d'image (`printBitmapRow`).
pub fn print_bitmap_row(pos: u32, repeats: u32, data: &[u8], printhead_px: u32) -> Packet {
    let (_, counts) = count_pixels(data, printhead_px);
    let mut d = u16_bytes(pos).to_vec();
    d.extend(counts);
    d.push(repeats as u8);
    d.extend(data);
    Packet::new(cmd::PRINT_BITMAP_ROW, d)
}

/// Ligne d'au plus 6 points noirs, envoyée par positions (`printBitmapRowIndexed`).
pub fn print_bitmap_row_indexed(pos: u32, repeats: u32, data: &[u8], printhead_px: u32) -> Packet {
    let (_, counts) = count_pixels(data, printhead_px);
    let mut d = u16_bytes(pos).to_vec();
    d.extend(counts);
    d.push(repeats as u8);
    d.extend(index_pixels(data));
    Packet::new(cmd::PRINT_BITMAP_ROW_INDEXED, d)
}

/// Paquets de l'image (`writeImageDataSingleColor`, lignes de contrôle non envoyées comme pour la D110).
pub fn image_packets(img: &EncodedImage, printhead_px: u32) -> Vec<Packet> {
    let mut out = Vec::with_capacity(img.rows_data.len());
    for d in &img.rows_data {
        match (d.kind, &d.black) {
            (RowKind::Pixels, Some(black)) => out.push(if d.black_count <= 6 {
                print_bitmap_row_indexed(d.row_number, d.repeat, black, printhead_px)
            } else {
                print_bitmap_row(d.row_number, d.repeat, black, printhead_px)
            }),
            (RowKind::Void, _) => out.push(gen::print_empty_space(d.row_number, d.repeat)),
            _ => {}
        }
    }
    out
}
