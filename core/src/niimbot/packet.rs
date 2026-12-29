// SPDX-License-Identifier: AGPL-3.0-or-later
//! Paquets Niimbot (portage de `packets/packet.ts`, `packet_parser.ts`, `commands.ts`, `packet_generator.ts` de
//! niimbluelib 0.50.0) : `55 55 CMD LEN DATA… XOR AA AA`.

use super::ProtocolError;

/// En-tête et fin de paquet.
pub const HEAD: [u8; 2] = [0x55, 0x55];
pub const TAIL: [u8; 2] = [0xaa, 0xaa];

/// Identifiants des requêtes (client → imprimante), `RequestCommandId`.
pub mod cmd {
    pub const CONNECT: u8 = 0xc1;
    pub const CANCEL_PRINT: u8 = 0xda;
    pub const GET_PAPER_INFO: u8 = 0x59;
    pub const HEARTBEAT: u8 = 0xdc;
    pub const LABEL_POSITIONING_CALIBRATION: u8 = 0x8e;
    pub const PAGE_END: u8 = 0xe3;
    pub const PRINTER_LOG: u8 = 0x05;
    pub const PAGE_START: u8 = 0x03;
    pub const PRINT_BITMAP_ROW: u8 = 0x85;
    pub const PRINT_BITMAP_ROW_INDEXED: u8 = 0x83;
    pub const PRINT_CLEAR: u8 = 0x20;
    pub const PRINT_EMPTY_ROW: u8 = 0x84;
    pub const PRINT_END: u8 = 0xf3;
    pub const PRINTER_INFO: u8 = 0x40;
    pub const GET_PRINTER_CAPABILITIES: u8 = 0xaf;
    pub const PRINTER_STATUS_DATA: u8 = 0xa5;
    pub const PRINTER_RESET: u8 = 0x28;
    pub const PRINT_QUANTITY: u8 = 0x15;
    pub const PRINT_START: u8 = 0x01;
    pub const PRINT_STATUS: u8 = 0xa3;
    pub const RFID_INFO: u8 = 0x1a;
    pub const RFID_INFO2: u8 = 0x1c;
    pub const RFID_SUCCESS_TIMES: u8 = 0x54;
    pub const SET_AUTO_SHUTDOWN_TIME: u8 = 0x27;
    pub const SET_DENSITY: u8 = 0x21;
    pub const SET_PRINT_SPEED: u8 = 0x22;
    pub const SET_LABEL_TYPE: u8 = 0x23;
    pub const SET_LANGUAGE_TYPE: u8 = 0x26;
    pub const SET_VOLUME_LEVEL: u8 = 0x2e;
    pub const SET_ANTI_SETTER: u8 = 0x2f;
    pub const SET_PAGE_SIZE: u8 = 0x13;
    pub const SET_REVERSE_PRINTER_FEED_OR_MARGIN_TOP: u8 = 0x1e;
    pub const SOUND_SETTINGS: u8 = 0x58;
    pub const ANTI_FAKE: u8 = 0x0b;
    pub const GET_VOLUME_LEVEL: u8 = 0x70;
    pub const PRINT_TEST_PAGE: u8 = 0x5a;
    pub const START_FIRMWARE_UPGRADE: u8 = 0xf5;
    pub const FIRMWARE_CRC: u8 = 0x91;
    pub const FIRMWARE_COMMIT: u8 = 0x92;
    pub const FIRMWARE_CHUNK: u8 = 0x9b;
    pub const FIRMWARE_NO_MORE_CHUNKS: u8 = 0x9c;
    pub const PRINTER_CHECK_LINE: u8 = 0x86;
    pub const SET_CURRENT_TIME_FORMAT: u8 = 0x11;
    pub const GET_CURRENT_TIME_FORMAT_OR_TEMPLATE_INFO: u8 = 0x12;
    pub const PRINTER_CONFIG2: u8 = 0x07;
    pub const GET_KEY_FUNCTION: u8 = 0x09;
    pub const GET_PRINT_QUALITY: u8 = 0x0d;
    pub const GET_PRINTER_CONFIGURATION_WIFI: u8 = 0xa2;
    pub const TUBE_TYPE_AND_WIDTH: u8 = 0x0f;
    pub const HALF_CUT: u8 = 0x5c;
    pub const GET_PRINTER_USAGE: u8 = 0x19;
    pub const GET_TEMPLATE_HISTORY: u8 = 0x17;
    pub const GET_COMPRESS: u8 = 0x89;
    pub const GET_PRINTER_FREE: u8 = 0xc3;
    pub const PRINT_BITMAP_ROW_DOUBLE_COLOR: u8 = 0x8a;
    pub const PRINT_BITMAP_ROW_GRAY: u8 = 0x8d;
    pub const SET_LABEL_MATERIAL: u8 = 0x2d;
    pub const TUBE_SETTINGS: u8 = 0x0e;
    pub const PAUSE: u8 = 0xa6;
}

/// Identifiants des réponses (imprimante → client), `ResponseCommandId`.
pub mod resp {
    pub const NOT_SUPPORTED: u8 = 0x00;
    pub const CONNECT: u8 = 0xc2;
    pub const GET_PAPER_INFO: u8 = 0x69;
    pub const CANCEL_PRINT: u8 = 0xd0;
    pub const ANTI_FAKE: u8 = 0x0c;
    pub const HEARTBEAT_ADVANCED1: u8 = 0xdd;
    pub const HEARTBEAT_BASIC: u8 = 0xde;
    pub const HEARTBEAT_PRINTER_INFO: u8 = 0xdf;
    pub const HEARTBEAT_ADVANCED2: u8 = 0xd9;
    pub const LABEL_POSITIONING_CALIBRATION: u8 = 0x8f;
    pub const PAGE_START: u8 = 0x04;
    pub const PRINT_CLEAR: u8 = 0x30;
    pub const PRINTER_CHECK_LINE: u8 = 0xd3;
    pub const PRINT_END: u8 = 0xf4;
    pub const GET_PRINTER_CAPABILITIES: u8 = 0xbf;
    pub const PRINTER_LOG: u8 = 0x06;
    pub const PRINTER_INFO_AUTO_SHUTDOWN_TIME: u8 = 0x47;
    pub const PRINTER_INFO_BLUETOOTH_ADDRESS: u8 = 0x4d;
    pub const PRINTER_INFO_SPEED: u8 = 0x42;
    pub const PRINTER_INFO_DENSITY: u8 = 0x41;
    pub const PRINTER_INFO_LANGUAGE: u8 = 0x46;
    pub const PRINTER_INFO_CHARGE_LEVEL: u8 = 0x4a;
    pub const PRINTER_INFO_HARDWARE_VERSION: u8 = 0x4c;
    pub const PRINTER_INFO_LABEL_TYPE: u8 = 0x43;
    pub const PRINTER_INFO_PRINTER_CODE: u8 = 0x48;
    pub const PRINTER_INFO_SERIAL_NUMBER: u8 = 0x4b;
    pub const PRINTER_INFO_SOFTWARE_VERSION: u8 = 0x49;
    pub const PRINTER_INFO_PRINT_MODE: u8 = 0x4e;
    pub const PRINTER_INFO_AREA: u8 = 0x4f;
    pub const PRINTER_STATUS_DATA: u8 = 0xb5;
    pub const PRINTER_RESET: u8 = 0x38;
    pub const PRINT_STATUS: u8 = 0xb3;
    pub const PRINT_ERROR: u8 = 0xdb;
    pub const PRINT_QUANTITY: u8 = 0x16;
    pub const PRINT_START: u8 = 0x02;
    pub const RFID_INFO: u8 = 0x1b;
    pub const RFID_INFO2: u8 = 0x1d;
    pub const RFID_SUCCESS_TIMES: u8 = 0x64;
    pub const SET_AUTO_SHUTDOWN_TIME: u8 = 0x37;
    pub const SET_DENSITY: u8 = 0x31;
    pub const SET_PRINT_SPEED: u8 = 0x32;
    pub const SET_LABEL_TYPE: u8 = 0x33;
    pub const SET_LANGUAGE_TYPE: u8 = 0x36;
    pub const SET_VOLUME_LEVEL: u8 = 0x3e;
    pub const SET_ANTI_SETTER: u8 = 0x3f;
    pub const SET_PAGE_SIZE: u8 = 0x14;
    pub const PRINT_MARGIN_TOP: u8 = 0x1f;
    pub const SET_REVERSE_PRINTER_FEED: u8 = 0x1e;
    pub const SOUND_SETTINGS: u8 = 0x68;
    pub const PAGE_END: u8 = 0xe4;
    pub const PRINTER_PAGE_INDEX: u8 = 0xe0;
    pub const PRINT_TEST_PAGE: u8 = 0x6a;
    pub const GET_VOLUME_LEVEL: u8 = 0x71;
    pub const START_FIRMWARE_UPGRADE: u8 = 0xf6;
    pub const REQUEST_FIRMWARE_CRC: u8 = 0x90;
    pub const REQUEST_FIRMWARE_CHUNK: u8 = 0x9a;
    pub const FIRMWARE_CHECK_RESULT: u8 = 0x9d;
    pub const FIRMWARE_RESULT: u8 = 0x9e;
    pub const RESET_TIMEOUT: u8 = 0xc6;
    pub const SET_CURRENT_TIME_FORMAT: u8 = 0x11;
    pub const GET_CURRENT_TIME_FORMAT_OR_TEMPLATE_INFO: u8 = 0x12;
    pub const PRINTER_CONFIG2: u8 = 0x08;
    pub const GET_KEY_FUNCTION: u8 = 0x0a;
    pub const GET_PRINT_QUALITY: u8 = 0x0d;
    pub const GET_PRINTER_CONFIGURATION_WIFI: u8 = 0xb2;
    pub const TUBE_TYPE_AND_WIDTH: u8 = 0x0f;
    pub const HALF_CUT: u8 = 0x6c;
    pub const GET_PRINTER_USAGE: u8 = 0x19;
    pub const GET_TEMPLATE_HISTORY: u8 = 0x17;
    pub const GET_COMPRESS: u8 = 0x88;
    pub const GET_PRINTER_FREE: u8 = 0xc4;
    pub const SET_LABEL_MATERIAL: u8 = 0x3d;
    pub const TUBE_SETTINGS: u8 = 0x0e;
    pub const PAUSE: u8 = 0xb6;
}

/// Réponses attendues pour une requête (`commandsMap`) ; `None` = paquet sans réponse (lignes d'image…).
pub fn response_ids(request: u8) -> Option<&'static [u8]> {
    use cmd as c;
    use resp as r;
    Some(match request {
        c::PRINT_BITMAP_ROW
        | c::PRINT_BITMAP_ROW_INDEXED
        | c::PRINT_EMPTY_ROW
        | c::PRINT_BITMAP_ROW_DOUBLE_COLOR
        | c::PRINT_BITMAP_ROW_GRAY
        | c::FIRMWARE_CRC
        | c::FIRMWARE_CHUNK
        | c::FIRMWARE_NO_MORE_CHUNKS
        | c::FIRMWARE_COMMIT => return None,
        c::CONNECT => &[r::CONNECT],
        c::CANCEL_PRINT => &[r::CANCEL_PRINT],
        c::GET_PAPER_INFO => &[r::GET_PAPER_INFO],
        c::HEARTBEAT => &[r::HEARTBEAT_BASIC, r::HEARTBEAT_PRINTER_INFO, r::HEARTBEAT_ADVANCED1, r::HEARTBEAT_ADVANCED2],
        c::LABEL_POSITIONING_CALIBRATION => &[r::LABEL_POSITIONING_CALIBRATION],
        c::PAGE_END => &[r::PAGE_END],
        c::PRINTER_LOG => &[r::PRINTER_LOG],
        c::PAGE_START => &[r::PAGE_START],
        c::PRINT_CLEAR => &[r::PRINT_CLEAR],
        c::PRINT_END => &[r::PRINT_END],
        c::PRINTER_INFO => &[
            r::PRINTER_INFO_AREA,
            r::PRINTER_INFO_AUTO_SHUTDOWN_TIME,
            r::PRINTER_INFO_BLUETOOTH_ADDRESS,
            r::PRINTER_INFO_CHARGE_LEVEL,
            r::PRINTER_INFO_DENSITY,
            r::PRINTER_INFO_HARDWARE_VERSION,
            r::PRINTER_INFO_LABEL_TYPE,
            r::PRINTER_INFO_LANGUAGE,
            r::PRINTER_INFO_PRINTER_CODE,
            r::PRINTER_INFO_SERIAL_NUMBER,
            r::PRINTER_INFO_SOFTWARE_VERSION,
            r::PRINTER_INFO_SPEED,
            r::PRINTER_INFO_PRINT_MODE,
        ],
        c::GET_PRINTER_CAPABILITIES => &[r::GET_PRINTER_CAPABILITIES],
        c::PRINTER_STATUS_DATA => &[r::PRINTER_STATUS_DATA],
        c::PRINTER_RESET => &[r::PRINTER_RESET],
        c::PRINT_QUANTITY => &[r::PRINT_QUANTITY],
        c::PRINT_START => &[r::PRINT_START],
        c::PRINT_STATUS => &[r::PRINT_STATUS],
        c::RFID_INFO => &[r::RFID_INFO],
        c::RFID_INFO2 => &[r::RFID_INFO2],
        c::RFID_SUCCESS_TIMES => &[r::RFID_SUCCESS_TIMES],
        c::SET_AUTO_SHUTDOWN_TIME => &[r::SET_AUTO_SHUTDOWN_TIME],
        c::SET_DENSITY => &[r::SET_DENSITY],
        c::SET_PRINT_SPEED => &[r::SET_PRINT_SPEED],
        c::SET_LABEL_TYPE => &[r::SET_LABEL_TYPE],
        c::SET_LANGUAGE_TYPE => &[r::SET_LANGUAGE_TYPE],
        c::SET_VOLUME_LEVEL => &[r::SET_VOLUME_LEVEL],
        c::SET_ANTI_SETTER => &[r::SET_ANTI_SETTER],
        c::SET_PAGE_SIZE => &[r::SET_PAGE_SIZE],
        c::SET_REVERSE_PRINTER_FEED_OR_MARGIN_TOP => &[r::SET_REVERSE_PRINTER_FEED, r::PRINT_MARGIN_TOP],
        c::SOUND_SETTINGS => &[r::SOUND_SETTINGS],
        c::ANTI_FAKE => &[r::ANTI_FAKE],
        c::GET_VOLUME_LEVEL => &[r::GET_VOLUME_LEVEL],
        c::PRINT_TEST_PAGE => &[r::PRINT_TEST_PAGE],
        c::START_FIRMWARE_UPGRADE => &[r::START_FIRMWARE_UPGRADE],
        c::PRINTER_CHECK_LINE => &[r::PRINTER_CHECK_LINE],
        c::SET_CURRENT_TIME_FORMAT => &[r::SET_CURRENT_TIME_FORMAT],
        c::GET_CURRENT_TIME_FORMAT_OR_TEMPLATE_INFO => &[r::GET_CURRENT_TIME_FORMAT_OR_TEMPLATE_INFO],
        c::PRINTER_CONFIG2 => &[r::PRINTER_CONFIG2],
        c::GET_KEY_FUNCTION => &[r::GET_KEY_FUNCTION],
        c::GET_PRINT_QUALITY => &[r::GET_PRINT_QUALITY],
        c::GET_PRINTER_CONFIGURATION_WIFI => &[r::GET_PRINTER_CONFIGURATION_WIFI],
        c::TUBE_TYPE_AND_WIDTH => &[r::TUBE_TYPE_AND_WIDTH],
        c::HALF_CUT => &[r::HALF_CUT],
        c::GET_PRINTER_USAGE => &[r::GET_PRINTER_USAGE],
        c::GET_TEMPLATE_HISTORY => &[r::GET_TEMPLATE_HISTORY],
        c::GET_COMPRESS => &[r::GET_COMPRESS],
        c::GET_PRINTER_FREE => &[r::GET_PRINTER_FREE],
        c::SET_LABEL_MATERIAL => &[r::SET_LABEL_MATERIAL],
        c::TUBE_SETTINGS => &[r::TUBE_SETTINGS],
        c::PAUSE => &[r::PAUSE],
        _ => &[],
    })
}

/// Paquets à somme CRC32 (micrologiciel) et à longueur sur 2 octets (`crc32Packets`, `twoByteLengthPackets`).
const CRC32_IDS: [u8; 8] = [
    cmd::FIRMWARE_CHUNK,
    cmd::FIRMWARE_CRC,
    cmd::FIRMWARE_NO_MORE_CHUNKS,
    cmd::FIRMWARE_COMMIT,
    resp::REQUEST_FIRMWARE_CRC,
    resp::REQUEST_FIRMWARE_CHUNK,
    resp::FIRMWARE_CHECK_RESULT,
    resp::FIRMWARE_RESULT,
];
const LEN16_IDS: [u8; 1] = [cmd::PRINT_BITMAP_ROW_GRAY];

/// Cadrage d'un paquet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framing {
    /// Longueur sur 1 octet, somme XOR (cas général).
    Standard,
    /// Longueur sur 2 octets (lignes en niveaux de gris).
    Len16,
    /// Numéro de bloc + somme CRC32 (micrologiciel).
    Crc32 { chunk: u16 },
}

/// Paquet Niimbot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub command: u8,
    pub data: Vec<u8>,
    pub framing: Framing,
}

/// CRC32 IEEE (paquet `crc-32` de npm).
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for b in bytes {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// `Utils.u16ToBytes` : gros-boutiste.
pub fn u16_bytes(n: u32) -> [u8; 2] {
    [((n >> 8) & 0xff) as u8, (n % 256) as u8]
}

impl Packet {
    pub fn new(command: u8, data: impl Into<Vec<u8>>) -> Packet {
        Packet { command, data: data.into(), framing: Framing::Standard }
    }

    /// Requête sans réponse attendue (`oneWay`).
    pub fn one_way(&self) -> bool {
        matches!(self.framing, Framing::Crc32 { .. }) || response_ids(self.command).is_none()
    }

    /// Somme de contrôle (XOR de la commande, de la longueur et des données ; CRC32 pour le micrologiciel).
    pub fn checksum(&self) -> u32 {
        match self.framing {
            Framing::Standard => {
                let mut c = self.command ^ (self.data.len() as u8);
                for b in &self.data {
                    c ^= b;
                }
                u32::from(c)
            }
            Framing::Len16 => {
                let len = self.data.len();
                let mut c = self.command ^ ((len >> 8) & 0xff) as u8 ^ (len & 0xff) as u8;
                for b in &self.data {
                    c ^= b;
                }
                u32::from(c)
            }
            Framing::Crc32 { chunk } => {
                let mut buf = vec![self.command];
                buf.extend(u16_bytes(u32::from(chunk)));
                buf.push(self.data.len() as u8);
                buf.extend(&self.data);
                crc32(&buf)
            }
        }
    }

    /// Octets à envoyer. Le paquet `Connect` (0xC1) est précédé d'un octet 0x03.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut out = Vec::with_capacity(self.data.len() + 12);
        if self.command == cmd::CONNECT && self.framing == Framing::Standard {
            out.push(3);
        }
        out.extend(HEAD);
        out.push(self.command);
        match self.framing {
            Framing::Standard => {
                if self.data.len() > 0xff {
                    return Err(ProtocolError::new(format!("Packet data is too large for 8-bit length ({} > 255)", self.data.len())));
                }
                out.push(self.data.len() as u8);
                out.extend(&self.data);
                out.push(self.checksum() as u8);
            }
            Framing::Len16 => {
                if self.data.len() > 0xffff {
                    return Err(ProtocolError::new(format!("Packet data is too large for 16-bit length ({} > 65535)", self.data.len())));
                }
                out.extend(u16_bytes(self.data.len() as u32));
                out.extend(&self.data);
                out.push(self.checksum() as u8);
            }
            Framing::Crc32 { chunk } => {
                if self.data.len() > 0xff {
                    return Err(ProtocolError::new(format!("Packet data is too large for 8-bit length ({} > 255)", self.data.len())));
                }
                out.extend(u16_bytes(u32::from(chunk)));
                out.push(self.data.len() as u8);
                out.extend(&self.data);
                out.extend(self.checksum().to_be_bytes());
            }
        }
        out.extend(TAIL);
        Ok(out)
    }

    /// Lecture d'un paquet complet (contrôle de l'en-tête, de la taille, de la somme et de la fin).
    pub fn from_bytes(buf: &[u8], framing: Framing) -> Result<Packet, ProtocolError> {
        let (size_len, crc_len, extra) = match framing {
            Framing::Standard => (1, 1, 0),
            Framing::Len16 => (2, 1, 0),
            Framing::Crc32 { .. } => (1, 4, 2),
        };
        let min = 2 + 1 + extra + size_len + crc_len + 2;
        if buf.len() < min {
            return Err(ProtocolError::new(format!("Packet is too small ({} < {min})", buf.len())));
        }
        if buf[..2] != HEAD {
            return Err(ProtocolError::new("Invalid packet head"));
        }
        let command = buf[2];
        let mut pos = 3;
        let framing = match framing {
            Framing::Crc32 { .. } => {
                let chunk = u16::from_be_bytes([buf[3], buf[4]]);
                pos += 2;
                Framing::Crc32 { chunk }
            }
            f => f,
        };
        let len = if size_len == 2 { usize::from(u16::from_be_bytes([buf[pos], buf[pos + 1]])) } else { usize::from(buf[pos]) };
        pos += size_len;
        if buf.len() != min + len {
            return Err(ProtocolError::new(format!("Invalid packet size ({} !== {})", buf.len(), min + len)));
        }
        let data = buf[pos..pos + len].to_vec();
        pos += len;
        let sum = if crc_len == 4 { u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]) } else { u32::from(buf[pos]) };
        pos += crc_len;
        if buf[pos..pos + 2] != TAIL {
            return Err(ProtocolError::new("Invalid packet tail"));
        }
        let p = Packet { command, data, framing };
        if p.checksum() != sum {
            return Err(ProtocolError::new(format!("Invalid packet checksum ({} !== {sum})", p.checksum())));
        }
        Ok(p)
    }
}

/// Découpe des octets reçus contenant un ou plusieurs paquets (`PacketParser.parsePacketBundle`). Erreur si les
/// octets ne forment pas exactement des paquets complets (paquet incomplet : attendre la suite).
pub fn parse_packet_bundle(buf: &[u8]) -> Result<Vec<Packet>, ProtocolError> {
    let mut chunks: Vec<(Framing, &[u8])> = Vec::new();
    let mut rest = buf;
    while !rest.is_empty() {
        if rest.len() < 2 || rest[..2] != HEAD || rest.len() < 3 {
            break;
        }
        let command = rest[2];
        let (framing, size_pos, size_len, crc) = if CRC32_IDS.contains(&command) {
            (Framing::Crc32 { chunk: 0 }, 5, 1, 4)
        } else if LEN16_IDS.contains(&command) {
            (Framing::Len16, 3, 2, 1)
        } else {
            (Framing::Standard, 3, 1, 1)
        };
        if rest.len() <= size_pos + size_len {
            break;
        }
        let mut size = usize::from(rest[size_pos]);
        if size_len == 2 {
            size = (size << 8) + usize::from(rest[size_pos + 1]);
        }
        if rest.len() <= size_pos + (size_len - 1) + size + crc + 2 {
            break;
        }
        let tail = size_pos + (size_len - 1) + size + crc + 1;
        if rest[tail..tail + 2] != TAIL {
            break;
        }
        chunks.push((framing, &rest[..tail + 2]));
        rest = &rest[tail + 2..];
    }
    let total: usize = chunks.iter().map(|(_, c)| c.len()).sum();
    if total != buf.len() {
        return Err(ProtocolError::new(format!("Splitted chunks data length not equals buffer length ({} !== {total})", buf.len())));
    }
    chunks.into_iter().map(|(f, c)| Packet::from_bytes(c, f)).collect()
}

/// Générateur de paquets (`PacketGenerator`), parties utiles à kabel et à la D110.
pub mod gen {
    use super::{cmd, u16_bytes, Packet};

    pub fn connect() -> Packet {
        Packet::new(cmd::CONNECT, [1])
    }
    pub fn printer_status_data() -> Packet {
        Packet::new(cmd::PRINTER_STATUS_DATA, [1])
    }
    pub fn rfid_info() -> Packet {
        Packet::new(cmd::RFID_INFO, [1])
    }
    pub fn rfid_info2() -> Packet {
        Packet::new(cmd::RFID_INFO2, [1])
    }
    pub fn get_printer_info(kind: u8) -> Packet {
        Packet::new(cmd::PRINTER_INFO, [kind])
    }
    pub fn get_sound_settings(sound: u8) -> Packet {
        Packet::new(cmd::SOUND_SETTINGS, [2, sound, 1])
    }
    pub fn set_sound_settings(sound: u8, on: bool) -> Packet {
        Packet::new(cmd::SOUND_SETTINGS, [1, sound, u8::from(on)])
    }
    pub fn set_auto_shutdown_time(time: u8) -> Packet {
        Packet::new(cmd::SET_AUTO_SHUTDOWN_TIME, [time])
    }
    pub fn heartbeat(kind: u8) -> Packet {
        Packet::new(cmd::HEARTBEAT, [kind])
    }
    pub fn set_density(value: u8) -> Packet {
        Packet::new(cmd::SET_DENSITY, [value])
    }
    pub fn set_label_type(value: u8) -> Packet {
        Packet::new(cmd::SET_LABEL_TYPE, [value])
    }
    /// D110 : hauteur (lignes, sens du rouleau) et largeur (colonnes, tête) en points.
    pub fn set_page_size_4b(rows: u32, cols: u32) -> Packet {
        let mut d = u16_bytes(rows).to_vec();
        d.extend(u16_bytes(cols));
        Packet::new(cmd::SET_PAGE_SIZE, d)
    }
    pub fn set_print_quantity(quantity: u32) -> Packet {
        Packet::new(cmd::PRINT_QUANTITY, u16_bytes(quantity))
    }
    pub fn print_status() -> Packet {
        Packet::new(cmd::PRINT_STATUS, [1])
    }
    pub fn print_start_1b() -> Packet {
        Packet::new(cmd::PRINT_START, [1])
    }
    pub fn print_end() -> Packet {
        Packet::new(cmd::PRINT_END, [1])
    }
    pub fn page_start() -> Packet {
        Packet::new(cmd::PAGE_START, [1])
    }
    pub fn page_end() -> Packet {
        Packet::new(cmd::PAGE_END, [1])
    }
    pub fn print_clear() -> Packet {
        Packet::new(cmd::PRINT_CLEAR, [1])
    }
    pub fn get_paper_info() -> Packet {
        Packet::new(cmd::GET_PAPER_INFO, [1])
    }
    pub fn get_printer_capabilities() -> Packet {
        Packet::new(cmd::GET_PRINTER_CAPABILITIES, [1])
    }
    pub fn check_line(line: u32) -> Packet {
        let mut d = u16_bytes(line).to_vec();
        d.push(1);
        Packet::new(cmd::PRINTER_CHECK_LINE, d)
    }
    /// Lignes vides (`printEmptySpace`).
    pub fn print_empty_space(pos: u32, repeats: u32) -> Packet {
        let mut d = u16_bytes(pos).to_vec();
        d.push(repeats as u8);
        Packet::new(cmd::PRINT_EMPTY_ROW, d)
    }
}
