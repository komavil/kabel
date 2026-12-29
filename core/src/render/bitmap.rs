// SPDX-License-Identifier: AGPL-3.0-or-later
//! Image 1 bit (noir / blanc), en orientation de lecture.

/// Image noir et blanc : `width` × `height` points, un octet par point (1 = noir), ligne par ligne.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Image compactée (8 points par octet, bit fort à gauche), comme `packBits` du TypeScript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedBits {
    pub width: u32,
    pub height: u32,
    pub bytes_per_row: u32,
    pub data: Vec<u8>,
}

impl Bitmap {
    /// Image blanche.
    pub fn new(width: u32, height: u32) -> Bitmap {
        Bitmap { width, height, data: vec![0; width as usize * height as usize] }
    }

    pub fn is_black(&self, x: u32, y: u32) -> bool {
        x < self.width && y < self.height && self.data[(y * self.width + x) as usize] != 0
    }

    pub fn set(&mut self, x: u32, y: u32, black: bool) {
        if x < self.width && y < self.height {
            self.data[(y * self.width + x) as usize] = u8::from(black);
        }
    }

    /// Nombre de points noirs.
    pub fn black_count(&self) -> usize {
        self.data.iter().filter(|b| **b != 0).count()
    }

    /// Nombre de points noirs dans le rectangle [x0, x1[ × [y0, y1[ (bornes rognées à l'image).
    pub fn black_in(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> usize {
        let (w, h) = (i64::from(self.width), i64::from(self.height));
        let mut n = 0;
        for y in y0.max(0)..y1.min(h) {
            for x in x0.max(0)..x1.min(w) {
                if self.data[(y * w + x) as usize] != 0 {
                    n += 1;
                }
            }
        }
        n
    }

    /// Lignes `top` à `top + h` (bande imprimée).
    pub fn crop_rows(&self, top: u32, h: u32) -> Bitmap {
        let top = top.min(self.height);
        let h = h.min(self.height - top);
        let w = self.width as usize;
        Bitmap { width: self.width, height: h, data: self.data[top as usize * w..(top + h) as usize * w].to_vec() }
    }

    /// Image tournée de 180°.
    pub fn rotate_180(&self) -> Bitmap {
        let mut data = self.data.clone();
        data.reverse();
        Bitmap { width: self.width, height: self.height, data }
    }

    /// Pixels RGBA (noir opaque / blanc opaque), pour un `ImageData` de canvas ou un PNG.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() * 4);
        for b in &self.data {
            let v = if *b != 0 { 0 } else { 255 };
            out.extend_from_slice(&[v, v, v, 255]);
        }
        out
    }

    /// Image 1 bit compactée (8 points par octet, bit fort à gauche).
    pub fn pack_bits(&self) -> PackedBits {
        let bpr = self.width.div_ceil(8);
        let mut out = vec![0u8; (bpr * self.height) as usize];
        for y in 0..self.height {
            for x in 0..self.width {
                if self.is_black(x, y) {
                    out[(y * bpr + (x >> 3)) as usize] |= 0x80 >> (x & 7);
                }
            }
        }
        PackedBits { width: self.width, height: self.height, bytes_per_row: bpr, data: out }
    }

    /// Inverse de [`Bitmap::pack_bits`].
    pub fn from_packed(width: u32, height: u32, packed: &[u8]) -> Bitmap {
        let bpr = width.div_ceil(8);
        let mut b = Bitmap::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let byte = packed.get((y * bpr + (x >> 3)) as usize).copied().unwrap_or(0);
                b.set(x, y, byte & (0x80 >> (x & 7)) != 0);
            }
        }
        b
    }
}
