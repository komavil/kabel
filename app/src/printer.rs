// SPDX-License-Identifier: AGPL-3.0-or-later
//! Imprimante : liaison Bluetooth ([`crate::ble`]) + machines à états du protocole Niimbot
//! (`kabel_core::niimbot::protocol`) : connexion, battement de cœur toutes les 2 s, impression.
//!
//! Déroulé repris de niimbluelib (kabel 1.x) : `negotiateAndGetPrinterInfo` à la connexion, puis battement de cœur
//! (5 échecs de suite = déconnexion), suspendu pendant l'impression ; impression `newPrintTask("D110")` →
//! `printInit` → pages → `waitForFinished` → `printEnd` (tout dans [`PrintJob`]).

use crate::ble::{self, ConnectError, Link, Sinks};
use crate::i18n::{t, tp};
use crate::model::FoundPrinter;
use crate::platform::{self, sleep};
use crate::state::{self, app, Link as LinkState, Origin, Progress, ToastKind};
use futures::channel::mpsc::{unbounded, UnboundedReceiver};
use futures::lock::Mutex;
use futures::{FutureExt, StreamExt};
use kabel_core::niimbot::protocol::{
    clamp_copies, heartbeat_packet, parse_heartbeat, Action, PrintPhase, HEARTBEAT_INTERVAL_MS, HEARTBEAT_TIMEOUT_MS, PACKET_INTERVAL_MS,
};
use kabel_core::niimbot::{encode_image, Connector, PrintJob, PrintOptions, ProtocolError, Request};
use kabel_core::render::print_image;
use kabel_core::types::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::cell::RefCell;
use std::rc::Rc;

/// Une machine du protocole, conduite par [`drive`].
trait Machine {
    fn next(&mut self) -> Action;
    fn receive(&mut self, data: &[u8]);
    fn timeout(&mut self);
}

macro_rules! machine {
    ($t:ty) => {
        impl Machine for $t {
            fn next(&mut self) -> Action {
                <$t>::next(self)
            }
            fn receive(&mut self, data: &[u8]) {
                <$t>::receive(self, data)
            }
            fn timeout(&mut self) {
                <$t>::timeout(self)
            }
        }
    };
}
machine!(Connector);
machine!(PrintJob);
machine!(Request);

/// Liaison ouverte : transport, notifications reçues, exclusivité (battement de cœur / impression).
struct Session {
    link: Link,
    rx: Mutex<UnboundedReceiver<Vec<u8>>>,
    busy: Mutex<()>,
    model_id: Option<u16>,
    protocol_version: Option<u8>,
    /// Numéro de session : un battement de cœur d'une session fermée s'arrête.
    serial: u64,
}

thread_local! {
    static SESSION: RefCell<Option<Rc<Session>>> = const { RefCell::new(None) };
    static SERIAL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn session() -> Option<Rc<Session>> {
    SESSION.with(|s| s.borrow().clone())
}

/// Conduit une machine jusqu'à `Done` / `Failed`. `progress` est appelé après chaque étape.
async fn drive<M: Machine>(m: &mut M, s: &Session, mut progress: impl FnMut(&M)) -> Result<(), ProtocolError> {
    let mut rx = s.rx.lock().await;
    // notifications reçues hors déroulé (battement de cœur tardif) : ignorées
    while rx.try_recv().is_ok() {}
    loop {
        match m.next() {
            Action::Send { data, .. } => {
                s.link.write(&data).await.map_err(ProtocolError::new)?;
                sleep(PACKET_INTERVAL_MS).await;
            }
            Action::Await { timeout_ms } => {
                let mut timer = gloo_timers::future::TimeoutFuture::new(timeout_ms).fuse();
                futures::select! {
                    data = rx.next() => match data {
                        Some(d) => m.receive(&d),
                        None => return Err(ProtocolError::new("Disconnected")),
                    },
                    _ = timer => m.timeout(),
                }
            }
            Action::Sleep { ms } => sleep(ms).await,
            Action::Done => return Ok(()),
            Action::Failed(e) => return Err(e),
        }
        progress(m);
    }
}

/// Imprimante disponible ? (appli installée : toujours ; PWA : Web Bluetooth).
pub fn bluetooth_available() -> bool {
    platform::is_tauri() || ble::web_bluetooth_available()
}

/// Bouton « Connecter » : fenêtre du navigateur (PWA) ou dialogue « Choisir l'imprimante » (appli installée).
pub fn connect_clicked() {
    if !bluetooth_available() {
        state::toast(ToastKind::Err, t("Web Bluetooth indisponible : utiliser Chrome ou Edge (Windows, Android), en HTTPS."));
        return;
    }
    if platform::is_tauri() {
        app().picker_open.set(true);
    } else {
        spawn_local(async { connect(None).await });
    }
}

fn lost() -> Rc<dyn Fn()> {
    Rc::new(|| {
        SESSION.with(|s| s.borrow_mut().take());
        let a = app();
        if a.printer.with_untracked(|p| p.link == LinkState::Connected) {
            state::toast(ToastKind::Warn, t("Imprimante déconnectée."));
        }
        a.printer.update(|p| {
            if p.link != LinkState::Connecting {
                p.link = LinkState::Disconnected;
            }
            p.battery = None;
        });
    })
}

/// Connexion : liaison Bluetooth, puis négociation (`Connector`). `target` : imprimante choisie (appli installée).
pub async fn connect(target: Option<FoundPrinter>) {
    disconnect().await;
    let a = app();
    let (tx, rx) = unbounded::<Vec<u8>>();
    let sinks = Sinks { rx: tx, lost: lost() };
    a.printer.update(|p| p.link = LinkState::Connecting);
    let opened = match &target {
        Some(f) => ble::connect_native(f, sinks).await.map(|l| (l, f.name.clone())).map_err(ConnectError::Failed),
        None => ble::connect_web(sinks).await,
    };
    let (link, name) = match opened {
        Ok(x) => x,
        Err(ConnectError::Cancelled) => {
            a.printer.update(|p| p.link = LinkState::Disconnected);
            return;
        }
        Err(ConnectError::Failed(e)) => {
            a.printer.update(|p| p.link = LinkState::Disconnected);
            state::toast(ToastKind::Err, tp("Connexion impossible : {e}", &[("e", e)]));
            return;
        }
    };
    let serial = SERIAL.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    let mut s = Session { link, rx: Mutex::new(rx), busy: Mutex::new(()), model_id: None, protocol_version: None, serial };
    let mut c = Connector::new();
    if let Err(e) = drive(&mut c, &s, |_| {}).await {
        s.link.close().await;
        a.printer.update(|p| p.link = LinkState::Disconnected);
        state::toast(ToastKind::Err, tp("Connexion impossible : {e}", &[("e", e.message)]));
        return;
    }
    let info = c.info().clone();
    s.model_id = info.model_id;
    s.protocol_version = info.protocol_version;
    let meta = info.model();
    if let Some(f) = &target {
        platform::ls_set(ble::LAST_PRINTER_KEY, &f.address);
    }
    a.printer.set(state::PrinterState {
        link: LinkState::Connected,
        name: name.clone(),
        model: meta.map(|m| m.model.to_string()),
        task: info.print_task().map(String::from),
        battery: info.battery_percents,
        head_px: info.printhead_width.map(u32::from).filter(|w| *w > 0).unwrap_or(kabel_core::formats::D110_HEAD_PX),
        density_min: meta.map(|m| m.density_min).unwrap_or(1),
        density_max: meta.map(|m| m.density_max).unwrap_or(3),
        density_default: meta.map(|m| m.density_default).unwrap_or(2),
    });
    let s = Rc::new(s);
    SESSION.with(|x| *x.borrow_mut() = Some(s.clone()));
    state::toast(ToastKind::Ok, tp("Connectée : {nom}.", &[("nom", if name.is_empty() { a.printer.get_untracked().label() } else { name })]));
    spawn_local(heartbeat(s));
}

/// Battement de cœur toutes les 2 s (batterie) ; 5 échecs de suite = imprimante perdue.
async fn heartbeat(s: Rc<Session>) {
    let mut failed = 0;
    loop {
        sleep(HEARTBEAT_INTERVAL_MS).await;
        let alive = session().is_some_and(|c| c.serial == s.serial);
        if !alive {
            return;
        }
        let Some(_guard) = s.busy.try_lock() else { continue };
        let mut r = Request::new(heartbeat_packet(s.protocol_version), HEARTBEAT_TIMEOUT_MS);
        let ok = drive(&mut r, &s, |_| {}).await.is_ok();
        match r.response().map(|p| parse_heartbeat(p, s.model_id)) {
            Some(Ok(h)) if ok => {
                failed = 0;
                if let Some(b) = h.battery_percents {
                    app().printer.update(|p| p.battery = Some(b));
                }
            }
            _ => {
                failed += 1;
                if failed >= 5 {
                    drop(_guard);
                    if session().is_some_and(|c| c.serial == s.serial) {
                        state::toast(ToastKind::Err, t("L'imprimante ne répond plus."));
                        disconnect().await;
                    }
                    return;
                }
            }
        }
    }
}

pub async fn disconnect() {
    let s = SESSION.with(|x| x.borrow_mut().take());
    if let Some(s) = s {
        s.link.close().await;
    }
    app().printer.update(|p| {
        p.link = if bluetooth_available() { LinkState::Disconnected } else { LinkState::NoBluetooth };
        p.battery = None;
    });
}

/// Image envoyée à l'imprimante pour une ligne (bande de la tête, orientation de lecture).
pub fn page_image(t: &Template, v: &Values, head_px: u32) -> (kabel_core::Bitmap, kabel_core::Bitmap, Vec<String>) {
    let r = kabel_core::render_label(t, v);
    let page = print_image(&r.image, &t.size, head_px);
    let w = r.warnings.iter().map(crate::i18n::msg).collect();
    (r.image, page, w)
}

/// Imprime une série d'étiquettes (une page par ligne, `copies` exemplaires) puis l'ajoute à l'historique
/// (`printRows` de kabel 1.x). Renvoie vrai si tout est imprimé.
pub async fn print_rows(tpl: Template, rows: Vec<Values>, copies: u32, origin: Origin) -> bool {
    let a = app();
    let Some(s) = session().filter(|_| a.printer.with_untracked(|p| p.connected())) else {
        state::toast(ToastKind::Err, t("Connecter d'abord l'imprimante (bouton « Connecter » en haut)."));
        return false;
    };
    if rows.is_empty() {
        state::toast(ToastKind::Err, t("Aucune étiquette à imprimer."));
        return false;
    }
    if a.progress.with_untracked(Option::is_some) {
        state::toast(ToastKind::Err, t("Impression déjà en cours."));
        return false;
    }
    let p = a.printer.get_untracked();
    let copies = clamp_copies(f64::from(copies));
    let density = state::density();
    let total = rows.len() as u32 * copies;
    let n_pages = rows.len();
    a.progress.set(Some(Progress { text: tp("Envoi de l'étiquette {i}/{n}…", &[("i", "1".into()), ("n", n_pages.to_string())]), pct: 0, done: 0, total, origin }));
    let direction = kabel_core::niimbot::model_by_id(s.model_id.unwrap_or(0)).map(|m| m.print_direction).unwrap_or(kabel_core::niimbot::PrintDirection::Left);
    let mut pages = Vec::with_capacity(rows.len());
    let mut warnings: Vec<String> = Vec::new();
    let mut first_full = None;
    for r in &rows {
        let (full, page, w) = page_image(&tpl, r, p.head_px);
        for x in w {
            if !warnings.contains(&x) {
                warnings.push(x);
            }
        }
        if first_full.is_none() {
            first_full = Some(full);
        }
        pages.push(encode_image(&page, direction));
    }
    if !warnings.is_empty() {
        state::toast(ToastKind::Warn, warnings.iter().take(3).cloned().collect::<Vec<_>>().join(" "));
    }
    let opts = PrintOptions { density, copies, ..PrintOptions::default() };
    let mut job = PrintJob::new(pages, opts, p.head_px);
    let result = {
        let _guard = s.busy.lock().await;
        drive(&mut job, &s, |j: &PrintJob| {
            let pr = j.progress();
            let text = match pr.phase {
                PrintPhase::SendingPage(i) if i < n_pages => tp("Envoi de l'étiquette {i}/{n}…", &[("i", (i + 1).to_string()), ("n", n_pages.to_string())]),
                PrintPhase::Done => t("Terminé."),
                _ => tp(
                    "Impression {p}/{total} ({pct} %)",
                    &[
                        ("p", pr.page.min(total).to_string()),
                        ("total", total.to_string()),
                        ("pct", ((u32::from(pr.page_print_progress) + u32::from(pr.page_feed_progress)) / 2).to_string()),
                    ],
                ),
            };
            let done = match pr.phase {
                PrintPhase::SendingPage(i) if i < n_pages => i as u32 * copies,
                PrintPhase::WaitingPage(i) => i as u32 * copies + pr.page.min(copies),
                PrintPhase::WaitingFinished | PrintPhase::Ending | PrintPhase::RfidAfterPrint | PrintPhase::Done => total,
                _ => 0,
            };
            let pct = (done * 100).checked_div(total).unwrap_or(0);
            a.progress.set(Some(Progress { text, pct, done, total, origin }));
        })
        .await
    };
    a.progress.set(None);
    if let Err(e) = result {
        state::toast(ToastKind::Err, tp("Impression interrompue : {e}", &[("e", e.message)]));
        return false;
    }
    let thumb = first_full.as_ref().map(|f| crate::canvas::thumb_data_url(f, 240));
    let entry = HistoryEntry {
        id: None,
        date: platform::now_iso(),
        template_name: tpl.name.clone(),
        template: tpl.clone(),
        rows: rows.clone(),
        copies,
        density,
        printer: Some(p.model.clone().unwrap_or(p.name.clone())).filter(|x| !x.is_empty()),
        thumb,
    };
    if let Err(e) = state::add_history(entry).await {
        state::toast(ToastKind::Err, tp("Historique non enregistré : {e}", &[("e", e)]));
    }
    let n = rows.len() * copies as usize;
    state::toast(ToastKind::Ok, tp("{n} étiquette(s) imprimée(s).", &[("n", n.to_string())]));
    true
}
