// SPDX-License-Identifier: AGPL-3.0-or-later
//! Matrices QR et barres Code128 (portage de `src/codes.ts`).
//!
//! - **QR** : comme qrcode-generator 2.0.4 appelé par kabel (`qrcode(0, "M")`, mode octet sur l'UTF-8 du texte) :
//!   correction M, plus petite version qui contient les données, masque choisi par la pénalité `getLostPoint` de
//!   qrcode-generator (portée ici, calculée comme lui avec les zones de format / version laissées blanches). La
//!   construction (codage, Reed-Solomon, placement) vient du crate `qrcode`. Matrices identiques à celles du
//!   TypeScript : vérifié par `tests/oracle.rs`.
//! - **Code128** : portage de l'encodeur `CODE128_AUTO` de JsBarcode 3.12.3 (choix automatique des jeux A/B/C,
//!   même suite de barres). Aucune crate Rust ne fait ce choix automatique à l'identique (`barcoders` exige le jeu
//!   de départ), d'où le portage.

use crate::i18n::Msg;
use qrcode::bits::Bits;
use qrcode::canvas::{Canvas, MaskPattern};
use qrcode::types::{Color, EcLevel, Version};

const MASKS: [MaskPattern; 8] = [
    MaskPattern::Checkerboard,
    MaskPattern::HorizontalLines,
    MaskPattern::VerticalLines,
    MaskPattern::DiagonalLines,
    MaskPattern::LargeCheckerboard,
    MaskPattern::Fields,
    MaskPattern::Diamonds,
    MaskPattern::Meadow,
];

fn modules(canvas: &Canvas, n: usize) -> Vec<Vec<bool>> {
    let colors = canvas.clone().into_colors();
    (0..n).map(|r| (0..n).map(|c| colors[r * n + c] == Color::Dark).collect()).collect()
}

/// Pénalité `QRUtil.getLostPoint` de qrcode-generator.
fn lost_point(m: &[Vec<bool>]) -> f64 {
    let n = m.len();
    let dark = |r: usize, c: usize| m[r][c];
    let mut lost = 0.0;
    for row in 0..n {
        for col in 0..n {
            let mut same = 0;
            let d = dark(row, col);
            for r in -1i32..=1 {
                let rr = row as i32 + r;
                if rr < 0 || rr >= n as i32 {
                    continue;
                }
                for c in -1i32..=1 {
                    let cc = col as i32 + c;
                    if cc < 0 || cc >= n as i32 || (r == 0 && c == 0) {
                        continue;
                    }
                    if d == dark(rr as usize, cc as usize) {
                        same += 1;
                    }
                }
            }
            if same > 5 {
                lost += f64::from(3 + same - 5);
            }
        }
    }
    for row in 0..n - 1 {
        for col in 0..n - 1 {
            let count = [dark(row, col), dark(row + 1, col), dark(row, col + 1), dark(row + 1, col + 1)].iter().filter(|b| **b).count();
            if count == 0 || count == 4 {
                lost += 3.0;
            }
        }
    }
    let pattern = |get: &dyn Fn(usize) -> bool| get(0) && !get(1) && get(2) && get(3) && get(4) && !get(5) && get(6);
    for row in 0..n {
        for col in 0..n - 6 {
            if pattern(&|k| dark(row, col + k)) {
                lost += 40.0;
            }
        }
    }
    for col in 0..n {
        for row in 0..n - 6 {
            if pattern(&|k| dark(row + k, col)) {
                lost += 40.0;
            }
        }
    }
    let dark_count = m.iter().flatten().filter(|b| **b).count();
    let ratio = (100.0 * dark_count as f64 / n as f64 / n as f64 - 50.0).abs() / 5.0;
    lost + ratio * 10.0
}

/// Matrice telle que qrcode-generator l'évalue pendant le choix du masque (`makeImpl(true, …)`) : informations de
/// format, module sombre fixe et informations de version laissés blancs.
fn blank_format_areas(m: &mut [Vec<bool>], version: i16) {
    let n = m.len();
    for i in 0..15 {
        let r = if i < 6 { i } else if i < 8 { i + 1 } else { n - 15 + i };
        m[r][8] = false;
        let c = if i < 8 { n - i - 1 } else if i < 9 { 15 - i } else { 15 - i - 1 };
        m[8][c] = false;
    }
    m[n - 8][8] = false;
    if version >= 7 {
        for i in 0..18 {
            m[i / 3][i % 3 + n - 11] = false;
            m[i % 3 + n - 11][i / 3] = false;
        }
    }
}

/// Matrice QR (`true` = module noir), correction d'erreur M, version choisie automatiquement, données en octets UTF-8.
pub fn qr_matrix(text: &str) -> Result<Vec<Vec<bool>>, Msg> {
    let data = text.as_bytes();
    let overflow = || Msg::new("QR impossible : {e}").with("e", "code length overflow");
    let mut chosen = None;
    for v in 1..=40i16 {
        let version = Version::Normal(v);
        let mut bits = Bits::new(version);
        if bits.push_byte_data(data).is_err() {
            continue;
        }
        if bits.max_len(EcLevel::M).is_ok_and(|max| bits.len() <= max) {
            chosen = Some((v, bits));
            break;
        }
    }
    let (v, mut bits) = chosen.ok_or_else(overflow)?;
    let version = Version::Normal(v);
    bits.push_terminator(EcLevel::M).map_err(|_| overflow())?;
    let (data_cw, ec_cw) = qrcode::ec::construct_codewords(&bits.into_bytes(), version, EcLevel::M).map_err(|_| overflow())?;
    let mut base = Canvas::new(version, EcLevel::M);
    base.draw_all_functional_patterns();
    base.draw_data(&data_cw, &ec_cw);
    let n = version.width() as usize;
    let mut best: Option<(f64, Canvas)> = None;
    for mask in MASKS {
        let mut c = base.clone();
        c.apply_mask(mask);
        let mut m = modules(&c, n);
        blank_format_areas(&mut m, v);
        let lost = lost_point(&m);
        if best.as_ref().is_none_or(|(b, _)| *b > lost) {
            best = Some((lost, c));
        }
    }
    let (_, canvas) = best.ok_or_else(overflow)?;
    Ok(modules(&canvas, n))
}

// ---------------------------------------------------------------------------------------------------------------
// Code128 (JsBarcode CODE128_AUTO)

const BARS: [&str; 107] = [
    "11011001100", "11001101100", "11001100110", "10010011000", "10010001100", "10001001100", "10011001000", "10011000100",
    "10001100100", "11001001000", "11001000100", "11000100100", "10110011100", "10011011100", "10011001110", "10111001100",
    "10011101100", "10011100110", "11001110010", "11001011100", "11001001110", "11011100100", "11001110100", "11101101110",
    "11101001100", "11100101100", "11100100110", "11101100100", "11100110100", "11100110010", "11011011000", "11011000110",
    "11000110110", "10100011000", "10001011000", "10001000110", "10110001000", "10001101000", "10001100010", "11010001000",
    "11000101000", "11000100010", "10110111000", "10110001110", "10001101110", "10111011000", "10111000110", "10001110110",
    "11101110110", "11010001110", "11000101110", "11011101000", "11011100010", "11011101110", "11101011000", "11101000110",
    "11100010110", "11101101000", "11101100010", "11100011010", "11101111010", "11001000010", "11110001010", "10100110000",
    "10100001100", "10010110000", "10010000110", "10000101100", "10000100110", "10110010000", "10110000100", "10011010000",
    "10011000010", "10000110100", "10000110010", "11000010010", "11001010000", "11110111010", "11000010100", "10001111010",
    "10100111100", "10010111100", "10010011110", "10111100100", "10011110100", "10011110010", "11110100100", "11110010100",
    "11110010010", "11011011110", "11011110110", "11110110110", "10101111000", "10100011110", "10001011110", "10111101000",
    "10111100010", "11110101000", "11110100010", "10111011110", "10111101110", "11101011110", "11110101110", "11010000100",
    "11010010000", "11010011100", "1100011101011",
];

const SET_A: u8 = 0;
const SET_B: u8 = 1;
const SET_C: u8 = 2;
const SHIFT: u32 = 98;
const MODULO: u32 = 103;
const STOP: usize = 106;

fn in_a(c: u32) -> bool {
    c <= 0x5f || (0xc8..=0xcf).contains(&c)
}
fn in_b(c: u32) -> bool {
    (0x20..=0x7f).contains(&c) || (0xc8..=0xcf).contains(&c)
}
fn digit(c: Option<&u32>) -> bool {
    c.is_some_and(|c| (0x30..=0x39).contains(c))
}

/// Longueur du préfixe qui correspond à `^(\xCF*[0-9]{2}\xCF*)*`.
fn match_set_c(s: &[u32]) -> usize {
    let mut end = 0;
    loop {
        let mut i = end;
        while s.get(i) == Some(&0xcf) {
            i += 1;
        }
        if !(digit(s.get(i)) && digit(s.get(i + 1))) {
            return end;
        }
        i += 2;
        while s.get(i) == Some(&0xcf) {
            i += 1;
        }
        end = i;
    }
}

fn run_len(s: &[u32], set: fn(u32) -> bool) -> usize {
    s.iter().take_while(|c| set(**c)).count()
}

fn auto_select_from_ab(s: &[u32], is_a: bool) -> Option<Vec<u32>> {
    let set: fn(u32) -> bool = if is_a { in_a } else { in_b };
    // ^(R+?)(([0-9]{2}){2,})([^0-9]|$) : plus court préfixe suivi d'une suite paire d'au moins 4 chiffres.
    let mut k = 1;
    while k <= s.len() && set(s[k - 1]) {
        let digits = s[k..].iter().take_while(|c| digit(Some(c))).count();
        if digits >= 4 && digits % 2 == 0 {
            let mut out = s[..k].to_vec();
            out.push(204);
            out.extend(auto_select_from_c(&s[k..])?);
            return Some(out);
        }
        k += 1;
    }
    let chars = run_len(s, set);
    if chars == 0 {
        // JsBarcode lève alors une TypeError (match nul) : caractère hors des jeux A et B (0xD0-0xD3).
        return None;
    }
    if chars == s.len() {
        return Some(s.to_vec());
    }
    let mut out = s[..chars].to_vec();
    out.push(if is_a { 205 } else { 206 });
    out.extend(auto_select_from_ab(&s[chars..], !is_a)?);
    Some(out)
}

fn auto_select_from_c(s: &[u32]) -> Option<Vec<u32>> {
    let len = match_set_c(s);
    if len == s.len() {
        return Some(s.to_vec());
    }
    let rest = &s[len..];
    let is_a = run_len(rest, in_a) >= run_len(rest, in_b);
    let mut out = s[..len].to_vec();
    out.push(if is_a { 206 } else { 205 });
    out.extend(auto_select_from_ab(rest, is_a)?);
    Some(out)
}

fn auto(s: &[u32]) -> Option<Vec<u32>> {
    let mut out = if match_set_c(s) >= 2 {
        let mut o = vec![210];
        o.extend(auto_select_from_c(s)?);
        o
    } else {
        let is_a = run_len(s, in_a) > run_len(s, in_b);
        let mut o = vec![if is_a { 208 } else { 209 }];
        o.extend(auto_select_from_ab(s, is_a)?);
        o
    };
    // /[\xCD\xCE]([^])[\xCD\xCE]/ (première occurrence) → 203 (SHIFT) + caractère
    if let Some(i) = (0..out.len().saturating_sub(2)).find(|&i| matches!(out[i], 205 | 206) && matches!(out[i + 2], 205 | 206)) {
        let c = out[i + 1];
        out.splice(i..i + 3, [203, c]);
    }
    Some(out)
}

fn valid_code(c: u32) -> bool {
    c <= 0x7f || (0xc8..=0xd3).contains(&c)
}

fn bar(index: u32) -> &'static str {
    BARS.get(index as usize).copied().unwrap_or("")
}

/// Modules Code128 (« 1 » = barre, « 0 » = espace), jeu A/B/C choisi automatiquement. ASCII uniquement.
pub fn code128_modules(text: &str) -> Result<String, Msg> {
    if text.is_empty() {
        return Err(Msg::new("Code-barres vide."));
    }
    let ascii_only = || Msg::new("Code128 : caractères ASCII uniquement (pas d'accents).");
    // JsBarcode travaille en unités UTF-16 : tout caractère hors 0x00-0x7F / 0xC8-0xD3 est refusé.
    let input: Vec<u32> = text.encode_utf16().map(u32::from).collect();
    let data = if input.iter().all(|c| valid_code(*c)) {
        auto(&input).ok_or_else(|| Msg::new("Code128 : caractère non pris en charge."))?
    } else {
        input
    };
    // CODE128.valid() : données (sans le caractère de départ) non vides et dans 0x00-0x7F / 0xC8-0xD3.
    if data.len() < 2 || !data[1..].iter().all(|c| valid_code(*c)) {
        return Err(ascii_only());
    }
    let start_index = data[0].wrapping_sub(105);
    let mut set = match start_index {
        103 => SET_A,
        104 => SET_B,
        105 => SET_C,
        _ => return Err(ascii_only()),
    };
    let mut bytes: std::collections::VecDeque<u32> = data[1..].iter().copied().collect();
    let mut result = String::from(bar(start_index));
    let mut checksum: u32 = 0;
    let mut pos: u32 = 1;
    while let Some(&first) = bytes.front() {
        let index;
        if first >= 200 {
            bytes.pop_front();
            index = first - 105;
            match index {
                101 => set = SET_A,
                100 => set = SET_B,
                99 => set = SET_C,
                _ => {
                    if (set == SET_A || set == SET_B) && index == SHIFT {
                        if let Some(next) = bytes.front_mut() {
                            *next = if set == SET_A {
                                if *next > 95 { *next - 96 } else { *next }
                            } else if *next < 32 {
                                *next + 96
                            } else {
                                *next
                            };
                        }
                    }
                }
            }
        } else if set == SET_A {
            let c = bytes.pop_front().unwrap_or(0);
            index = if c < 32 { c + 64 } else { c - 32 };
        } else if set == SET_B {
            index = bytes.pop_front().unwrap_or(32).wrapping_sub(32);
        } else {
            let a = bytes.pop_front().unwrap_or(48).wrapping_sub(48);
            let b = bytes.pop_front().unwrap_or(48).wrapping_sub(48);
            index = a.wrapping_mul(10).wrapping_add(b);
        }
        result.push_str(bar(index));
        checksum = checksum.wrapping_add(index.wrapping_mul(pos));
        pos += 1;
    }
    result.push_str(bar((checksum.wrapping_add(start_index)) % MODULO));
    result.push_str(BARS[STOP]);
    Ok(result)
}
