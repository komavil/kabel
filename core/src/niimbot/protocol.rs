// SPDX-License-Identifier: AGPL-3.0-or-later
//! Échanges avec l'imprimante sous forme de machines à états (sans E/S, sans horloge).
//!
//! niimbluelib enchaîne des `await` (envoi, attente de réponse, minuteries). Ici chaque déroulé est une machine que
//! le transport (Web Bluetooth, plugin blec…) fait avancer :
//!
//! ```text
//! loop {
//!     match machine.next() {
//!         Action::Send { data, .. } => { attendre PACKET_INTERVAL_MS ; écrire `data` (écriture sans réponse) }
//!         Action::Await { timeout_ms } => { attendre des notifications : machine.receive(&octets) ;
//!                                           si rien après timeout_ms : machine.timeout() }
//!         Action::Sleep { ms } => attendre ms
//!         Action::Done => break,
//!         Action::Failed(e) => return Err(e),
//!     }
//! }
//! ```
//!
//! Déroulés portés de niimbluelib 0.50.0 :
//! - [`Connector`] : `negotiateAndGetPrinterInfo` (Connect, PrinterStatusData si protocole v3, modèle, n° de série,
//!   adresse, batterie, extinction auto, sons, infos de tête, versions de secours, capacités si protocole ≥ 4, puis
//!   lecture RFID / papier) ;
//! - [`PrintJob`] : la tâche « D110 » telle que `src/printer.ts` l'utilise (printInit → [printPage(image, copies)
//!   → waitForPageFinished] × n → waitForFinished → printEnd, même en cas d'erreur), puis la lecture RFID
//!   déclenchée par l'évènement `printend` ;
//! - [`Request`] : une requête isolée (battement de cœur…).

use super::encoder::{image_packets, EncodedImage};
use super::models::{find_print_task, model_by_id, ModelMeta};
use super::packet::{gen, parse_packet_bundle, resp, Packet};
use super::ProtocolError;
use std::collections::VecDeque;

/// Pause entre deux paquets (`packetIntervalMs` de niimbluelib), à respecter par le transport avant chaque écriture.
pub const PACKET_INTERVAL_MS: u32 = 10;
/// Délai de réponse par défaut (`DEFAULT_PACKET_TIMEOUT`).
pub const DEFAULT_TIMEOUT_MS: u32 = 1_000;
/// Délai des lectures RFID (`rfidInfo`, `rfidInfo2`).
pub const RFID_TIMEOUT_MS: u32 = 5_500;
/// Délai du battement de cœur.
pub const HEARTBEAT_TIMEOUT_MS: u32 = 500;
/// Intervalle du battement de cœur (`heartbeatIntervalMs`).
pub const HEARTBEAT_INTERVAL_MS: u32 = 2_000;
/// Paquets reçus gardés pour une attente ultérieure (`pendingPacketsCapacity`).
const PENDING_CAPACITY: usize = 32;

/// Ce que le transport doit faire maintenant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Écrire ces octets. `response_timeout_ms` : `Some` si une réponse est attendue (l'appel suivant à `next()`
    /// rendra `Await` tant qu'elle n'est pas arrivée), `None` pour un paquet sans réponse.
    Send { data: Vec<u8>, response_timeout_ms: Option<u32> },
    /// Attendre des notifications de l'imprimante (`receive`), au plus `timeout_ms`, puis appeler `timeout()`.
    Await { timeout_ms: u32 },
    /// Attendre `ms` millisecondes puis rappeler `next()`.
    Sleep { ms: u32 },
    /// Déroulé terminé avec succès.
    Done,
    /// Déroulé terminé en erreur.
    Failed(ProtocolError),
}

#[derive(Clone, Debug)]
enum Op {
    Request { packet: Packet, timeout_ms: u32, attempts: u8 },
    Sleep(u32),
}

/// Déroulé : opération courante, résultat de cette opération, issue finale.
trait Script {
    fn op(&mut self) -> Option<Op>;
    fn on_response(&mut self, r: Result<Packet, ProtocolError>);
    fn on_slept(&mut self) {}
    fn outcome(&self) -> Result<(), ProtocolError>;
}

#[derive(Debug)]
enum State {
    Idle,
    Sleeping,
    Waiting { ids: Vec<u8>, timeout_ms: u32, attempts_left: u8, bytes: Vec<u8>, result: Option<Result<Packet, ProtocolError>> },
    Resend { timeout_ms: u32, attempts_left: u8, ids: Vec<u8>, bytes: Vec<u8> },
    Finished,
}

/// Lien avec l'imprimante : réassemblage des notifications et paquets en attente (`processRawPacket`,
/// `waitForPacket`, `pendingPackets`).
#[derive(Debug)]
struct Link {
    rx: Vec<u8>,
    pending: VecDeque<Packet>,
    state: State,
}

fn hex_ids(ids: &[u8]) -> String {
    ids.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(", ")
}

/// Nom d'un code d'erreur d'impression (`PrinterErrorCode`).
pub fn printer_error_name(code: u8) -> &'static str {
    match code {
        1 => "CoverOpen",
        2 => "LackPaper",
        3 => "LowBattery",
        4 => "BatteryException",
        5 => "UserCancel",
        6 => "DataError",
        7 => "Overheat",
        8 => "PaperOutException",
        9 => "PrinterBusy",
        10 => "NoPrinterHead",
        11 => "TemperatureLow",
        12 => "PrinterHeadLoose",
        13 => "NoRibbon",
        14 => "WrongRibbon",
        15 => "UsedRibbon",
        16 => "WrongPaper",
        17 => "SetPaperFail",
        18 => "SetPrintModeFail",
        19 => "SetPrintDensityFail",
        20 => "WriteRfidFail",
        21 => "SetMarginFail",
        22 => "CommunicationException",
        23 => "Disconnect",
        24 => "CanvasParameterError",
        25 => "RotationParameterException",
        26 => "JsonParameterException",
        27 => "B3sAbnormalPaperOutput",
        28 => "ECheckPaper",
        29 => "RfidTagNotWritten",
        30 => "SetPrintDensityNoSupport",
        31 => "SetPrintModeNoSupport",
        32 => "SetPrintLabelMaterialError",
        33 => "SetPrintLabelMaterialNoSupport",
        34 => "NotSupportWrittenRfid",
        50 => "IllegalPage",
        51 => "IllegalRibbonPage",
        52 => "ReceiveDataTimeout",
        53 => "NonDedicatedRibbon",
        _ => "unknown",
    }
}

/// Paquet d'erreur → erreur ; autre paquet → réponse.
fn accept(p: Packet) -> Result<Packet, ProtocolError> {
    match p.command {
        resp::PRINT_ERROR => {
            if p.data.len() != 1 {
                return Err(ProtocolError::new("Array length must be 1"));
            }
            let code = p.data[0];
            Err(ProtocolError { message: format!("Print error {code}: {}", printer_error_name(code)), printer_error: Some(code) })
        }
        resp::NOT_SUPPORTED => Err(ProtocolError { message: "Feature not supported".into(), printer_error: Some(0) }),
        _ => Ok(p),
    }
}

impl Link {
    fn new() -> Link {
        Link { rx: Vec::new(), pending: VecDeque::new(), state: State::Idle }
    }

    fn take_pending(&mut self, ids: &[u8]) -> Option<Packet> {
        if ids.is_empty() {
            return None;
        }
        let i = self.pending.iter().rposition(|p| ids.contains(&p.command))?;
        self.pending.remove(i)
    }

    fn receive(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        self.rx.extend_from_slice(data);
        if self.rx.len() > 1 && self.rx[..2] != super::packet::HEAD {
            self.rx.clear();
            return;
        }
        let Ok(packets) = parse_packet_bundle(&self.rx) else { return };
        if packets.is_empty() {
            return;
        }
        self.rx.clear();
        for p in packets {
            let mut consumed = false;
            if let State::Waiting { ids, result: result @ None, .. } = &mut self.state {
                let matches = ids.is_empty() || ids.contains(&p.command) || p.command == resp::PRINT_ERROR || p.command == resp::NOT_SUPPORTED;
                if matches {
                    *result = Some(accept(p.clone()));
                    consumed = true;
                }
            }
            if !consumed {
                self.pending.push_back(p);
                if self.pending.len() > PENDING_CAPACITY {
                    self.pending.pop_front();
                }
            }
        }
    }

    fn send(&mut self, bytes: Vec<u8>, ids: Vec<u8>, timeout_ms: u32, attempts_left: u8) -> Action {
        let result = self.take_pending(&ids).map(accept);
        self.state = State::Waiting { ids, timeout_ms, attempts_left, bytes: bytes.clone(), result };
        Action::Send { data: bytes, response_timeout_ms: Some(timeout_ms) }
    }

    fn next(&mut self, script: &mut dyn Script) -> Action {
        loop {
            match std::mem::replace(&mut self.state, State::Idle) {
                State::Finished => {
                    self.state = State::Finished;
                    return match script.outcome() {
                        Ok(()) => Action::Done,
                        Err(e) => Action::Failed(e),
                    };
                }
                State::Sleeping => script.on_slept(),
                State::Resend { timeout_ms, attempts_left, ids, bytes } => return self.send(bytes, ids, timeout_ms, attempts_left),
                State::Waiting { ids, timeout_ms, attempts_left, bytes, result } => match result {
                    None => {
                        self.state = State::Waiting { ids, timeout_ms, attempts_left, bytes, result: None };
                        return Action::Await { timeout_ms };
                    }
                    Some(Err(_)) if attempts_left > 1 => {
                        self.state = State::Resend { timeout_ms, attempts_left: attempts_left - 1, ids, bytes };
                    }
                    Some(r) => script.on_response(r),
                },
                State::Idle => match script.op() {
                    None => self.state = State::Finished,
                    Some(Op::Sleep(ms)) => {
                        self.state = State::Sleeping;
                        return Action::Sleep { ms };
                    }
                    Some(Op::Request { packet, timeout_ms, attempts }) => {
                        let bytes = match packet.to_bytes() {
                            Ok(b) => b,
                            Err(e) => {
                                script.on_response(Err(e));
                                continue;
                            }
                        };
                        if packet.one_way() {
                            script.on_response(Ok(Packet::new(0xff, Vec::new())));
                            return Action::Send { data: bytes, response_timeout_ms: None };
                        }
                        let ids = super::packet::response_ids(packet.command).unwrap_or(&[]).to_vec();
                        return self.send(bytes, ids, timeout_ms, attempts.max(1));
                    }
                },
            }
        }
    }

    fn timeout(&mut self) {
        if let State::Waiting { ids, result: result @ None, .. } = &mut self.state {
            *result = Some(Err(ProtocolError::new(format!("Timeout waiting response (waited for {})", hex_ids(ids)))));
        }
    }
}

/// Machine à états générique : un déroulé + le lien.
pub struct Machine<S> {
    link: Link,
    script: S,
}

#[allow(private_bounds)]
impl<S: Script> Machine<S> {
    fn with(script: S) -> Machine<S> {
        Machine { link: Link::new(), script }
    }

    /// Prochaine action du transport.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Action {
        self.link.next(&mut self.script)
    }

    /// Octets reçus de l'imprimante (notification de la caractéristique série), éventuellement fragmentés.
    pub fn receive(&mut self, data: &[u8]) {
        self.link.receive(data);
    }

    /// La réponse attendue n'est pas arrivée dans le délai.
    pub fn timeout(&mut self) {
        self.link.timeout();
    }

    /// Une réponse est-elle attendue ?
    pub fn awaiting(&self) -> bool {
        matches!(self.link.state, State::Waiting { result: None, .. })
    }

    /// Paquets reçus sans être attendus (gardés pour une requête suivante, comme niimbluelib).
    pub fn pending(&self) -> impl Iterator<Item = &Packet> {
        self.link.pending.iter()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Lecture des réponses (PacketParser)

fn at_least(p: &Packet, n: usize) -> Result<(), ProtocolError> {
    if p.data.len() < n {
        Err(ProtocolError::new(format!("Array length must be at least {n}")))
    } else {
        Ok(())
    }
}
fn exactly(p: &Packet, n: usize) -> Result<(), ProtocolError> {
    if p.data.len() != n {
        Err(ProtocolError::new(format!("Array length must be {n}")))
    } else {
        Ok(())
    }
}

/// État d'impression (`parsePrintStatusResponse`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrintStatus {
    pub page: u16,
    pub page_print_progress: u8,
    pub page_feed_progress: u8,
    pub error: u8,
}

pub fn parse_print_status(p: &Packet) -> Result<PrintStatus, ProtocolError> {
    at_least(p, 4)?;
    let d = &p.data;
    Ok(PrintStatus {
        page: u16::from_be_bytes([d[0], d[1]]),
        page_print_progress: d[2],
        page_feed_progress: d[3],
        error: if d.len() == 10 { d[6] } else { 0 },
    })
}

/// Données du battement de cœur (`HeartbeatData`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeartbeatData {
    pub lid_closed: Option<bool>,
    pub battery_percents: Option<u8>,
    pub paper_inserted: Option<bool>,
    pub paper_rfid_success: Option<bool>,
    pub ribbon_rfid_success: Option<bool>,
    pub ribbon_inserted: Option<bool>,
    pub temperature: Option<u8>,
}

/// Paquet de battement de cœur selon le protocole (Advanced1, ou Advanced2 si protocole ≥ 3).
pub fn heartbeat_packet(protocol_version: Option<u8>) -> Packet {
    gen::heartbeat(if protocol_version.is_some_and(|v| v >= 3) { 4 } else { 1 })
}

/// Réponse au battement de cœur (`parseHeartbeatAdvanced1Response` / `parseHeartbeatAdvanced2Response`).
pub fn parse_heartbeat(p: &Packet, model_id: Option<u16>) -> Result<HeartbeatData, ProtocolError> {
    let d = &p.data;
    let mut h = HeartbeatData::default();
    match p.command {
        resp::HEARTBEAT_ADVANCED1 => {
            match d.len() {
                10 => {
                    h.lid_closed = Some(d[8] == 0);
                    h.battery_percents = Some(d[9]);
                }
                13 => {
                    h.lid_closed = Some(d[9] == 0);
                    h.battery_percents = Some(d[10]);
                    h.paper_inserted = Some(d[11] == 0);
                    h.paper_rfid_success = Some(d[12] != 0);
                }
                19 => {
                    h.lid_closed = Some(d[15] == 0);
                    h.battery_percents = Some(d[16]);
                    h.paper_inserted = Some(d[17] == 0);
                    h.paper_rfid_success = Some(d[18] != 0);
                }
                20 => {
                    h.paper_inserted = Some(d[18] == 0);
                    h.paper_rfid_success = Some(d[19] != 0);
                }
                _ => return Err(ProtocolError::new("Invalid heartbeat length")),
            }
            const INVERTED_LID: [u16; 13] = [512, 514, 513, 2304, 1792, 3584, 5120, 2560, 3840, 4352, 272, 273, 274];
            if model_id.is_some_and(|m| INVERTED_LID.contains(&m)) {
                h.lid_closed = h.lid_closed.map(|l| !l);
            }
        }
        resp::HEARTBEAT_ADVANCED2 => {
            at_least(p, 9)?;
            h.battery_percents = Some(d[2]);
            h.temperature = Some(d[3]);
            h.lid_closed = Some(d[4] == 0);
            h.paper_inserted = Some(d[5] == 0);
            h.paper_rfid_success = Some(d[6] != 0);
            h.ribbon_rfid_success = Some(d[7] != 0);
            h.ribbon_inserted = Some(d[8] == 0);
        }
        _ => return Err(ProtocolError::new("Unsupported heartbeat response")),
    }
    if let Some(b) = h.battery_percents.filter(|b| *b <= 4) {
        h.battery_percents = Some(b * 25);
    }
    Ok(h)
}

/// Étiquette RFID du rouleau (`parseRfidInfoResponse`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RfidInfo {
    pub tag_present: bool,
    pub uuid: String,
    pub bar_code: String,
    pub serial_number: String,
    pub all_paper: i32,
    pub used_paper: i32,
    pub consumables_type: u8,
}

fn parse_rfid(p: &Packet) -> Result<RfidInfo, ProtocolError> {
    let mut info = RfidInfo { all_paper: -1, used_paper: -1, ..Default::default() };
    if p.data.len() == 1 {
        return Ok(info);
    }
    let d = &p.data;
    let mut pos = 0usize;
    let mut take = |n: usize| -> Result<&[u8], ProtocolError> {
        let s = d.get(pos..pos + n).ok_or_else(|| ProtocolError::new("Tried to read too much data"))?;
        pos += n;
        Ok(s)
    };
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    info.tag_present = true;
    info.uuid = hex(take(8)?);
    let n = take(1)?[0] as i8;
    info.bar_code = String::from_utf8_lossy(take(n.max(0) as usize)?).into_owned();
    let n = take(1)?[0] as i8;
    info.serial_number = String::from_utf8_lossy(take(n.max(0) as usize)?).into_owned();
    let a = take(2)?;
    info.all_paper = i32::from(u16::from_be_bytes([a[0], a[1]]));
    let u = take(2)?;
    info.used_paper = i32::from(u16::from_be_bytes([u[0], u[1]]));
    info.consumables_type = take(1)?[0];
    Ok(info)
}

/// Informations de l'imprimante (`PrinterInfo` de niimbluelib).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrinterInfo {
    pub connect_result: Option<u8>,
    pub protocol_version: Option<u8>,
    pub support_color: Option<bool>,
    pub model_id: Option<u16>,
    pub serial: Option<String>,
    pub mac: Option<String>,
    pub battery_percents: Option<u8>,
    pub auto_shutdown_time: u8,
    pub connection_sound: bool,
    pub power_sound: bool,
    /// Largeur de tête en points (96 sur la D110) ; `None` si l'imprimante ne la donne pas.
    pub printhead_width: Option<u16>,
    pub hardware_version: Option<String>,
    pub software_version: Option<String>,
    pub resolution_class: Option<u8>,
    /// Réponse brute `GetPrinterCapabilities` (protocole ≥ 4), champs TLV non décodés.
    pub capabilities_raw: Option<Vec<u8>>,
    pub rfid: Option<RfidInfo>,
    pub rfid2: Option<RfidInfo>,
    /// Réponse brute `GetPaperInfo`.
    pub paper_info_raw: Option<Vec<u8>>,
}

impl PrinterInfo {
    /// Caractéristiques du modèle (table de niimbluelib).
    pub fn model(&self) -> Option<&'static ModelMeta> {
        self.model_id.and_then(model_by_id)
    }

    /// Tâche d'impression (`getPrintTaskType`).
    pub fn print_task(&self) -> Option<&'static str> {
        self.model().and_then(|m| find_print_task(m.model, self.protocol_version))
    }
}

fn version_pair(d: &[u8]) -> String {
    let v1 = f64::from(d[1]) / 100.0 + f64::from(d[0]);
    let v2 = (f64::from(d[0]) * 256.0 + f64::from(d[1])) / 100.0;
    format!("{v1:.2}/{v2:.2}")
}

// ---------------------------------------------------------------------------------------------------------------
// Connexion

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CStep {
    Connect,
    StatusData,
    Model,
    Serial,
    Mac,
    Battery,
    AutoShutdown,
    SoundBt,
    SoundPower,
    HeartbeatInfo,
    HwVersion,
    SwVersion,
    Capabilities,
    Rfid,
    PaperInfo,
    Rfid2,
    Done,
}

/// Déroulé de connexion (`negotiateAndGetPrinterInfo`).
pub struct ConnectScript {
    step: CStep,
    info: PrinterInfo,
    error: Option<ProtocolError>,
}

/// Connexion à l'imprimante (après l'ouverture du lien Bluetooth et l'abonnement aux notifications).
pub type Connector = Machine<ConnectScript>;

impl Connector {
    pub fn new() -> Connector {
        Machine::with(ConnectScript { step: CStep::Connect, info: PrinterInfo { auto_shutdown_time: 1, ..Default::default() }, error: None })
    }

    /// Informations recueillies.
    pub fn info(&self) -> &PrinterInfo {
        &self.script.info
    }
}

impl Default for Connector {
    fn default() -> Self {
        Connector::new()
    }
}

impl Script for ConnectScript {
    fn op(&mut self) -> Option<Op> {
        let (packet, timeout_ms) = match self.step {
            CStep::Connect => (gen::connect(), DEFAULT_TIMEOUT_MS),
            CStep::StatusData => (gen::printer_status_data(), DEFAULT_TIMEOUT_MS),
            CStep::Model => (gen::get_printer_info(8), DEFAULT_TIMEOUT_MS),
            CStep::Serial => (gen::get_printer_info(11), DEFAULT_TIMEOUT_MS),
            CStep::Mac => (gen::get_printer_info(13), DEFAULT_TIMEOUT_MS),
            CStep::Battery => (gen::get_printer_info(10), DEFAULT_TIMEOUT_MS),
            CStep::AutoShutdown => (gen::get_printer_info(7), DEFAULT_TIMEOUT_MS),
            CStep::SoundBt => (gen::get_sound_settings(1), DEFAULT_TIMEOUT_MS),
            CStep::SoundPower => (gen::get_sound_settings(2), DEFAULT_TIMEOUT_MS),
            CStep::HeartbeatInfo => (gen::heartbeat(3), DEFAULT_TIMEOUT_MS),
            CStep::HwVersion => (gen::get_printer_info(12), DEFAULT_TIMEOUT_MS),
            CStep::SwVersion => (gen::get_printer_info(9), DEFAULT_TIMEOUT_MS),
            CStep::Capabilities => (gen::get_printer_capabilities(), DEFAULT_TIMEOUT_MS),
            CStep::Rfid => (gen::rfid_info(), RFID_TIMEOUT_MS),
            CStep::PaperInfo => (gen::get_paper_info(), DEFAULT_TIMEOUT_MS),
            CStep::Rfid2 => (gen::rfid_info2(), RFID_TIMEOUT_MS),
            CStep::Done => return None,
        };
        Some(Op::Request { packet, timeout_ms, attempts: 1 })
    }

    fn on_response(&mut self, r: Result<Packet, ProtocolError>) {
        let info = &mut self.info;
        let fail = |e: ProtocolError, what: &str| ProtocolError { message: format!("{what}: Error: {}", e.message), printer_error: e.printer_error };
        let next = match self.step {
            CStep::Connect => match r.and_then(|p| at_least(&p, 1).map(|_| p.data[0])) {
                Ok(c) => {
                    info.connect_result = Some(c);
                    info.support_color = Some(false);
                    match c {
                        3 => CStep::StatusData,
                        2 => {
                            info.protocol_version = Some(1);
                            CStep::Model
                        }
                        _ => {
                            info.protocol_version = Some(0);
                            CStep::Model
                        }
                    }
                }
                Err(e) => {
                    self.error = Some(fail(e, "Unable to perform initial negotiate"));
                    CStep::Done
                }
            },
            CStep::StatusData => match r {
                Ok(p) => {
                    let mut v = 0;
                    if p.data.len() >= 13 {
                        info.support_color = Some(p.data[10] > 0);
                        let n = u32::from(p.data[11]) * 100 + u32::from(p.data[12]);
                        v = match n {
                            204..=299 => 3,
                            300..=301 => 4,
                            302.. => 5,
                            _ => 0,
                        };
                    }
                    info.protocol_version = Some(v);
                    CStep::Model
                }
                Err(e) => {
                    self.error = Some(fail(e, "Unable to perform initial negotiate"));
                    CStep::Done
                }
            },
            CStep::Model => {
                let id = r.and_then(|p| match p.data.len() {
                    0 => Err(ProtocolError::new("Array length must be at least 1")),
                    1 => Ok(u16::from(p.data[0]) << 8),
                    2 => Ok(u16::from_be_bytes([p.data[0], p.data[1]])),
                    _ => Err(ProtocolError::new("Array length must be 2")),
                });
                match id {
                    Ok(id) => {
                        info.model_id = Some(id);
                        CStep::Serial
                    }
                    Err(e) => {
                        self.error = Some(fail(e, "Unable to fetch printer info"));
                        CStep::Done
                    }
                }
            }
            CStep::Serial => {
                info.serial = r.ok().and_then(|p| match p.data.len() {
                    0 => None,
                    1..=3 => Some("-1".to_string()),
                    4..=7 => Some(p.data[..4].iter().map(|b| format!("{b:02X}")).collect()),
                    _ => Some(String::from_utf8_lossy(&p.data).into_owned()),
                });
                CStep::Mac
            }
            CStep::Mac => {
                info.mac = r.ok().filter(|p| !p.data.is_empty()).map(|p| p.data.iter().rev().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"));
                CStep::Battery
            }
            CStep::Battery => {
                info.battery_percents = r.ok().filter(|p| p.data.len() == 1).map(|p| if p.data[0] <= 4 { p.data[0] * 25 } else { p.data[0] });
                CStep::AutoShutdown
            }
            CStep::AutoShutdown => {
                info.auto_shutdown_time = r.ok().filter(|p| p.data.len() == 1).map(|p| p.data[0]).unwrap_or(1);
                CStep::SoundBt
            }
            CStep::SoundBt => {
                info.connection_sound = r.ok().filter(|p| p.data.len() == 3).is_some_and(|p| p.data[2] != 0);
                CStep::SoundPower
            }
            CStep::SoundPower => {
                info.power_sound = r.ok().filter(|p| p.data.len() == 3).is_some_and(|p| p.data[2] != 0);
                CStep::HeartbeatInfo
            }
            CStep::HeartbeatInfo => match r.and_then(|p| exactly(&p, 10).map(|_| p)) {
                Ok(p) => {
                    let d = &p.data;
                    info.hardware_version = Some(format!("{:.2}", f64::from(d[1]) / 100.0 + f64::from(d[0])));
                    info.software_version = Some(format!("{:.2}", f64::from(d[3]) / 100.0 + f64::from(d[2])));
                    info.printhead_width = Some(u16::from_be_bytes([d[4], d[5]]));
                    info.resolution_class = Some(d[6]);
                    self.after_versions()
                }
                Err(_) => CStep::HwVersion,
            },
            CStep::HwVersion => {
                info.hardware_version = r.ok().filter(|p| p.data.len() == 2).map(|p| version_pair(&p.data));
                CStep::SwVersion
            }
            CStep::SwVersion => {
                info.software_version = r.ok().filter(|p| p.data.len() == 2).map(|p| version_pair(&p.data));
                self.after_versions()
            }
            CStep::Capabilities => {
                info.capabilities_raw = r.ok().map(|p| p.data);
                CStep::Rfid
            }
            CStep::Rfid => {
                info.rfid = r.ok().and_then(|p| parse_rfid(&p).ok());
                CStep::PaperInfo
            }
            CStep::PaperInfo => {
                info.paper_info_raw = r.ok().filter(|p| p.data.len() >= 4).map(|p| p.data);
                CStep::Rfid2
            }
            CStep::Rfid2 => {
                info.rfid2 = r.ok().and_then(|p| parse_rfid(&p).ok());
                CStep::Done
            }
            CStep::Done => CStep::Done,
        };
        self.step = next;
    }

    fn outcome(&self) -> Result<(), ProtocolError> {
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
}

impl ConnectScript {
    fn after_versions(&self) -> CStep {
        if self.info.protocol_version.is_some_and(|v| v >= 4) {
            CStep::Capabilities
        } else {
            CStep::Rfid
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Impression (tâche « D110 »)

/// Options d'impression (`PrintOptions` de niimbluelib, valeurs de kabel par défaut).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrintOptions {
    /// Densité, déjà bornée par le modèle (D110 : 1 à 3).
    pub density: u8,
    /// Type de papier : 1 = étiquettes avec espaces (`LabelType.WithGaps`).
    pub label_type: u8,
    /// Exemplaires de chaque page (1 à 99 dans kabel).
    pub copies: u32,
    pub status_poll_interval_ms: u32,
    pub status_timeout_ms: u32,
    pub page_timeout_ms: u32,
    /// Lecture RFID / papier après l'impression (évènement `printend` de niimbluelib, `fetchRfidOnPrintEnd`).
    pub rfid_after_print: bool,
}

impl Default for PrintOptions {
    /// Valeurs de `src/printer.ts` : densité 2, étiquettes avec espaces, sondage toutes les 100 ms, délai 8 s.
    fn default() -> Self {
        PrintOptions {
            density: 2,
            label_type: 1,
            copies: 1,
            status_poll_interval_ms: 100,
            status_timeout_ms: 8_000,
            page_timeout_ms: 10_000,
            rfid_after_print: true,
        }
    }
}

/// Exemplaires bornés comme `src/printer.ts` (1 à 99, arrondi).
pub fn clamp_copies(copies: f64) -> u32 {
    crate::formats::js_round(copies).clamp(1.0, 99.0) as u32
}

/// Densité bornée par le modèle, arrondie.
pub fn clamp_density(density: f64, min: u8, max: u8) -> u8 {
    crate::formats::js_round(density).clamp(f64::from(min), f64::from(max)) as u8
}

/// Phase de l'impression (pour l'interface).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintPhase {
    Init,
    /// Envoi de la page (indice 0…).
    SendingPage(usize),
    /// Attente de la fin de la page (sondage de l'état).
    WaitingPage(usize),
    WaitingFinished,
    Ending,
    RfidAfterPrint,
    Done,
}

/// Avancement (`PrintProgressEvent`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrintProgress {
    pub phase: PrintPhase,
    /// Pages terminées selon l'imprimante.
    pub page: u32,
    /// Pages au total (pages × exemplaires).
    pub total: u32,
    pub page_print_progress: u8,
    pub page_feed_progress: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PStep {
    Init,
    Page(usize),
    Poll { finished: bool, sleeping: bool },
    End,
    Rfid(u8),
    Done,
}

/// Déroulé d'impression.
pub struct PrintScript {
    pages: Vec<EncodedImage>,
    opts: PrintOptions,
    printhead_px: u32,
    step: PStep,
    queue: VecDeque<(Packet, u32)>,
    page_index: usize,
    pages_printed: u32,
    total: u32,
    progress: PrintProgress,
    error: Option<ProtocolError>,
}

/// Impression d'une suite de pages sur une D110 (tâche « D110 » de niimbluelib).
pub type PrintJob = Machine<PrintScript>;

impl PrintJob {
    /// `pages` : images déjà encodées ([`super::encode_image`]) ; `printhead_px` : largeur de tête annoncée par
    /// l'imprimante (`PrinterInfo::printhead_width`, 0 si inconnue).
    pub fn new(pages: Vec<EncodedImage>, opts: PrintOptions, printhead_px: u32) -> PrintJob {
        let total = pages.len() as u32 * opts.copies;
        Machine::with(PrintScript {
            pages,
            opts,
            printhead_px,
            step: PStep::Init,
            queue: VecDeque::new(),
            page_index: 0,
            pages_printed: 0,
            total,
            progress: PrintProgress { phase: PrintPhase::Init, page: 0, total, page_print_progress: 0, page_feed_progress: 0 },
            error: None,
        })
    }

    pub fn progress(&self) -> PrintProgress {
        self.script.progress
    }
}

impl PrintScript {
    fn fill_init(&mut self) {
        let t = DEFAULT_TIMEOUT_MS;
        self.queue = VecDeque::from([
            (gen::set_density(self.opts.density), t),
            (gen::set_label_type(self.opts.label_type), t),
            (gen::print_start_1b(), t),
        ]);
    }

    fn fill_page(&mut self, i: usize) -> Result<(), ProtocolError> {
        let copies = self.opts.copies;
        if self.pages_printed + copies > self.total {
            return Err(ProtocolError::new("Trying to print too many pages (task totalPages may not be set correctly)"));
        }
        self.pages_printed += copies;
        let img = &self.pages[i];
        let t = self.opts.page_timeout_ms;
        let mut q = VecDeque::from([
            (gen::print_clear(), t),
            (gen::page_start(), t),
            (gen::set_page_size_4b(img.rows, img.cols), t),
            (gen::set_print_quantity(copies), t),
        ]);
        q.extend(image_packets(img, self.printhead_px).into_iter().map(|p| (p, t)));
        q.push_back((gen::page_end(), t));
        self.queue = q;
        Ok(())
    }

    fn fail(&mut self, e: ProtocolError) {
        self.error = Some(e);
        self.queue.clear();
        self.step = PStep::End;
        self.progress.phase = PrintPhase::Ending;
    }

    fn start_poll(&mut self, finished: bool) {
        self.step = PStep::Poll { finished, sleeping: true };
        self.progress.phase = if finished { PrintPhase::WaitingFinished } else { PrintPhase::WaitingPage(self.page_index) };
        self.progress.page = 1;
        self.progress.page_print_progress = 0;
        self.progress.page_feed_progress = 0;
    }

    /// Étape suivante une fois la file vidée.
    fn advance(&mut self) {
        match self.step {
            PStep::Init => self.begin_page(0),
            PStep::Page(_) => self.start_poll(false),
            PStep::Poll { finished: false, .. } => {
                if self.page_index + 1 < self.pages.len() {
                    self.begin_page(self.page_index + 1);
                } else {
                    self.start_poll(true);
                }
            }
            PStep::Poll { finished: true, .. } => {
                self.step = PStep::End;
                self.progress.phase = PrintPhase::Ending;
            }
            _ => {}
        }
    }

    fn begin_page(&mut self, i: usize) {
        if i >= self.pages.len() {
            self.start_poll(true);
            return;
        }
        self.page_index = i;
        self.step = PStep::Page(i);
        self.progress.phase = PrintPhase::SendingPage(i);
        if let Err(e) = self.fill_page(i) {
            self.fail(e);
        }
    }
}

impl Script for PrintScript {
    fn op(&mut self) -> Option<Op> {
        loop {
            match self.step {
                PStep::Init | PStep::Page(_) => {
                    if self.step == PStep::Init && self.queue.is_empty() && self.progress.phase == PrintPhase::Init {
                        self.fill_init();
                        self.progress.phase = PrintPhase::SendingPage(usize::MAX);
                    }
                    if let Some((packet, timeout_ms)) = self.queue.front().cloned() {
                        return Some(Op::Request { packet, timeout_ms, attempts: 1 });
                    }
                    self.advance();
                }
                PStep::Poll { sleeping: true, .. } => return Some(Op::Sleep(self.opts.status_poll_interval_ms)),
                PStep::Poll { sleeping: false, .. } => {
                    return Some(Op::Request { packet: gen::print_status(), timeout_ms: self.opts.status_timeout_ms, attempts: 2 })
                }
                PStep::End => return Some(Op::Request { packet: gen::print_end(), timeout_ms: DEFAULT_TIMEOUT_MS, attempts: 1 }),
                PStep::Rfid(n) => {
                    let (packet, timeout_ms) = match n {
                        0 => (gen::rfid_info(), RFID_TIMEOUT_MS),
                        1 => (gen::get_paper_info(), DEFAULT_TIMEOUT_MS),
                        _ => (gen::rfid_info2(), RFID_TIMEOUT_MS),
                    };
                    return Some(Op::Request { packet, timeout_ms, attempts: 1 });
                }
                PStep::Done => return None,
            }
        }
    }

    fn on_slept(&mut self) {
        if let PStep::Poll { finished, .. } = self.step {
            self.step = PStep::Poll { finished, sleeping: false };
        }
    }

    fn on_response(&mut self, r: Result<Packet, ProtocolError>) {
        match self.step {
            PStep::Init | PStep::Page(_) => match r {
                Ok(_) => {
                    self.queue.pop_front();
                    if self.queue.is_empty() {
                        if self.step == PStep::Init {
                            self.progress.phase = PrintPhase::SendingPage(0);
                        }
                        self.advance();
                    }
                }
                Err(e) => self.fail(e),
            },
            PStep::Poll { finished, .. } => {
                let status = r.and_then(|p| {
                    let s = parse_print_status(&p)?;
                    if s.error != 0 {
                        return Err(ProtocolError {
                            message: format!("Print error {} (In_PrintStatus packet flag)", s.error),
                            printer_error: Some(s.error),
                        });
                    }
                    Ok(s)
                });
                match status {
                    Ok(s) => {
                        self.progress.page = u32::from(s.page);
                        self.progress.page_print_progress = s.page_print_progress;
                        self.progress.page_feed_progress = s.page_feed_progress;
                        if u32::from(s.page) == self.pages_printed {
                            self.step = PStep::Poll { finished, sleeping: false };
                            self.advance();
                        } else {
                            self.step = PStep::Poll { finished, sleeping: true };
                        }
                    }
                    Err(e) => self.fail(e),
                }
            }
            PStep::End => {
                match r.and_then(|p| exactly(&p, 1)) {
                    Ok(()) => {
                        if self.opts.rfid_after_print {
                            self.step = PStep::Rfid(0);
                            self.progress.phase = PrintPhase::RfidAfterPrint;
                        } else {
                            self.step = PStep::Done;
                        }
                    }
                    Err(e) => {
                        // Comme le `finally` de src/printer.ts : l'erreur de printEnd remplace l'erreur d'origine.
                        self.error = Some(e);
                        self.step = PStep::Done;
                    }
                }
                if self.step == PStep::Done {
                    self.progress.phase = PrintPhase::Done;
                }
            }
            PStep::Rfid(n) => {
                if n >= 2 {
                    self.step = PStep::Done;
                    self.progress.phase = PrintPhase::Done;
                } else {
                    self.step = PStep::Rfid(n + 1);
                }
            }
            PStep::Done => {}
        }
    }

    fn outcome(&self) -> Result<(), ProtocolError> {
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Requête isolée

/// Une requête et sa réponse (battement de cœur, réglage…).
pub struct RequestScript {
    packet: Option<(Packet, u32)>,
    response: Option<Result<Packet, ProtocolError>>,
}

pub type Request = Machine<RequestScript>;

impl Request {
    pub fn new(packet: Packet, timeout_ms: u32) -> Request {
        Machine::with(RequestScript { packet: Some((packet, timeout_ms)), response: None })
    }

    /// Réponse reçue (après `Action::Done`).
    pub fn response(&self) -> Option<&Packet> {
        self.script.response.as_ref().and_then(|r| r.as_ref().ok())
    }
}

impl Script for RequestScript {
    fn op(&mut self) -> Option<Op> {
        if self.response.is_some() {
            return None;
        }
        self.packet.clone().map(|(packet, timeout_ms)| Op::Request { packet, timeout_ms, attempts: 1 })
    }
    fn on_response(&mut self, r: Result<Packet, ProtocolError>) {
        self.response = Some(r);
    }
    fn outcome(&self) -> Result<(), ProtocolError> {
        match &self.response {
            Some(Err(e)) => Err(e.clone()),
            _ => Ok(()),
        }
    }
}
