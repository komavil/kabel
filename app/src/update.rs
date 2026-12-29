// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mises à jour (section *Mise à jour*, `#/maj`, et bandeau « version disponible ») : recherche à la demande
//! (« Rechercher maintenant ») et, seulement si l'utilisateur l'a accepté, automatique toutes les 24 h (contrôle
//! toutes les heures). Logique sans réseau (versions SemVer, release, SHA256SUMS, notes) : `kabel_core::maj`.
//!
//! Selon la façon dont kabel tourne (commande Rust `mode_maj` de l'appli installée) :
//! - `web` : PWA. `registration.update()` du service worker ; le nouveau worker s'active seul (`skipWaiting`) et
//!   « Recharger » affiche la nouvelle version. Le serveur décide de la version servie : pas de requête GitHub.
//! - `installee` : Windows installé. Dernière version lue sur l'API GitHub (version, date, notes, fichiers) ;
//!   « Télécharger et installer » = commande `maj_installer` (src-tauri/src/maj.rs) : installateur téléchargé,
//!   signature minisign et empreinte `SHA256SUMS` vérifiées, installation silencieuse (`/S`), relance.
//! - `android` : idem pour l'APK (`SHA256SUMS`), ouvert ensuite par l'installateur d'Android.
//! - `portable` : la page de la version s'ouvre (zip à déplier à la main, données `kabel-data` gardées).
//!
//! Requêtes : api.github.com (recherche), github.com et l'hôte des fichiers de GitHub (installation, appli
//! installée seulement). Aucune donnée de l'utilisateur.
//!
//! Conformité SignPath Foundation (2026-12-20) : aucune requête réseau automatique sans accord explicite. Au premier
//! lancement (utilisateurs 1.x compris) un dialogue demande « Rechercher automatiquement les mises à jour toutes les
//! 24 h ? » ; la réponse est gardée dans `kabel.maj.auto` ("1" / "0") et modifiable dans la section Mise à jour.
//! Sans « oui », seul le bouton « Rechercher maintenant » (demande explicite) contacte GitHub.

use crate::i18n::{t, tp};
use crate::platform::{self, invoke, is_tauri, ls_get, ls_set, now_ms, Channel};
use crate::state::{app, Maj};
use kabel_core::maj::{parse_release, plus_recente, Mode, API_LATEST};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const INTERVAL_MS: f64 = 24.0 * 3600.0 * 1000.0;
const LAST_KEY: &str = "kabel.maj.derniere";
pub const AUTO_KEY: &str = "kabel.maj.auto";

fn set(f: impl FnOnce(&mut Maj)) {
    app().maj.update(f);
}

/// Mode courant (connu après la première recherche ou au démarrage).
pub fn current_mode(m: &Maj) -> Mode {
    match m.mode.as_deref() {
        Some(x) => Mode::parse(x),
        None if is_tauri() => Mode::Portable,
        None => Mode::Web,
    }
}

async fn mode() -> Result<Mode, String> {
    if let Some(m) = app().maj.with_untracked(|m| m.mode.clone()) {
        return Ok(Mode::parse(&m));
    }
    let m = if is_tauri() { invoke("mode_maj", json!({})).await?.as_str().unwrap_or("portable").to_string() } else { "web".to_string() };
    set(|s| s.mode = Some(m.clone()));
    Ok(Mode::parse(&m))
}

/// Erreur d'une commande Rust (`{"cle": "<texte français>", "p": {…}}`) traduite ; sinon le texte tel quel.
fn command_error(e: &str) -> String {
    let Ok(v) = serde_json::from_str::<Value>(e) else { return e.to_string() };
    let Some(cle) = v.get("cle").and_then(Value::as_str) else { return e.to_string() };
    let params: Vec<(String, String)> = v
        .get("p")
        .and_then(Value::as_object)
        .map(|o| o.iter().map(|(k, x)| (k.clone(), x.as_str().map(String::from).unwrap_or_else(|| x.to_string()))).collect())
        .unwrap_or_default();
    let refs: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    tp(cle, &refs)
}

async fn check_github() -> Result<Option<String>, String> {
    let rel = parse_release(&platform::fetch_json(API_LATEST).await?).ok_or_else(|| t("Réponse GitHub inattendue."))?;
    let found = plus_recente(&rel.version, VERSION).then(|| rel.version.clone());
    set(|m| m.release = Some(rel));
    Ok(found)
}

async fn check_web() -> Result<Option<String>, String> {
    let Some(sw) = sw_container() else { return Ok(None) };
    let reg = wasm_bindgen_futures::JsFuture::from(sw.get_registration()).await.map_err(|e| platform::js_error_text(&e))?;
    if reg.is_undefined() {
        return Ok(None);
    }
    let reg: web_sys::ServiceWorkerRegistration = reg.unchecked_into();
    wasm_bindgen_futures::JsFuture::from(reg.update().map_err(|e| platform::js_error_text(&e))?).await.map_err(|e| platform::js_error_text(&e))?;
    // le nouveau worker (s'il y en a un) s'active seul ; controllerchange signale la version prête
    Ok(app().maj.with_untracked(|m| m.available.clone()))
}

fn sw_container() -> Option<web_sys::ServiceWorkerContainer> {
    let nav = platform::window().navigator();
    let has = js_sys::Reflect::has(&nav, &"serviceWorker".into()).unwrap_or(false);
    has.then(|| nav.service_worker())
}

/// Recherche maintenant (bouton, ou automatique quand 24 h sont passées et que l'utilisateur l'a accepté).
pub fn check() {
    let busy = app().maj.with_untracked(|m| m.busy || m.install.is_some());
    if busy {
        return;
    }
    set(|m| {
        m.busy = true;
        m.error = None;
        m.info = None;
    });
    spawn_local(async {
        let r = async {
            match mode().await? {
                Mode::Web => check_web().await,
                _ => check_github().await,
            }
        }
        .await;
        match r {
            Ok(found) => {
                let now = now_ms();
                ls_set(LAST_KEY, &now.to_string());
                set(|m| {
                    m.busy = false;
                    m.last = Some(now);
                    if found.is_some() || m.mode.as_deref() != Some("web") {
                        m.available = found;
                    }
                });
            }
            Err(e) => set(|m| {
                m.busy = false;
                m.error = Some(e);
            }),
        }
    });
}

/// Ce que fait le bouton principal pour ce mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// PWA : recharger la page (nouvelle version prête).
    Recharger,
    /// Windows installé, Android : télécharger, vérifier, installer.
    Installer,
    /// Portable, ou fichier absent de la release : ouvrir la page de la version.
    Page,
}

pub fn action(m: &Maj) -> Action {
    match current_mode(m) {
        Mode::Web => Action::Recharger,
        Mode::Portable => Action::Page,
        mode => match &m.release {
            Some(r) if r.asset_for(mode).is_some() && r.sums_for(mode).is_some() => Action::Installer,
            _ => Action::Page,
        },
    }
}

/// Bouton principal : recharge (PWA), télécharge + vérifie + installe (Windows installé, Android), ou ouvre la page
/// de la version (portable).
pub fn install() {
    let (act, rel, busy) = app().maj.with_untracked(|m| (action(m), m.release.clone(), m.install.is_some() || m.busy));
    if busy {
        return;
    }
    match act {
        Action::Recharger => {
            let _ = platform::window().location().reload();
        }
        Action::Page => {
            let Some(r) = rel else { return };
            open_url(r.page);
        }
        Action::Installer => {
            let Some(r) = rel else { return };
            set(|m| {
                m.install = Some(-1);
                m.etape = Some("telechargement".into());
                m.error = None;
                m.info = None;
            });
            spawn_local(async move {
                let res = run_installer(&r.version).await;
                set(|m| {
                    m.install = None;
                    m.etape = None;
                    match res {
                        // Windows : kabel se ferme pendant l'installation ; Android : installateur du système ouvert
                        Ok(()) => m.info = Some(t("L'installateur d'Android est ouvert : confirmez l'installation de la nouvelle version.")),
                        Err(e) => m.error = Some(e),
                    }
                });
            });
        }
    }
}

async fn run_installer(version: &str) -> Result<(), String> {
    let chan = Channel::new(move |ev: Value| {
        let etape = ev.get("etape").and_then(Value::as_str).unwrap_or("").to_string();
        let recu = ev.get("recu").and_then(Value::as_f64).unwrap_or(0.0);
        let total = ev.get("total").and_then(Value::as_f64).unwrap_or(0.0);
        set(|m| {
            m.install = Some(if etape == "telechargement" && total > 0.0 { ((recu * 100.0 / total).round() as i32).clamp(0, 100) } else { -1 });
            m.etape = Some(etape);
        });
    })?;
    let r = invoke("maj_installer", json!({ "version": version, "onEvent": chan.arg() })).await;
    drop(chan);
    r.map(|_| ()).map_err(|e| command_error(&e))
}

/// Ouvre une adresse dans le navigateur (appli installée) ou un nouvel onglet (PWA).
pub fn open_url(url: String) {
    if is_tauri() {
        spawn_local(async move {
            if let Err(e) = invoke("plugin:opener|open_url", json!({ "url": url })).await {
                set(|m| m.error = Some(e));
            }
        });
    } else {
        let _ = platform::window().open_with_url_and_target(&url, "_blank");
    }
}

fn auto() {
    let (ok, last) = app().maj.with_untracked(|m| (m.auto == Some(true), m.last));
    if ok && last.is_none_or(|d| now_ms() - d >= INTERVAL_MS) {
        check();
    }
}

/// Au démarrage : recherche si autorisée et si la dernière a plus de 24 h, puis contrôle toutes les heures.
pub fn start() {
    let last = ls_get(LAST_KEY).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.0);
    let ok = match ls_get(AUTO_KEY).as_deref() {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    };
    set(|m| {
        m.last = last;
        m.auto = ok;
    });
    spawn_local(async {
        let _ = mode().await;
    });
    if !is_tauri() {
        if let Some(sw) = sw_container() {
            // pas de contrôleur au chargement = première visite : l'activation du worker n'est pas une mise à jour
            let had = sw.controller().is_some();
            let cb = Closure::<dyn FnMut()>::new(move || {
                if had {
                    set(|m| m.available = Some(String::new()));
                }
            });
            let _ = sw.add_event_listener_with_callback("controllerchange", cb.as_ref().unchecked_ref());
            cb.forget();
            let _ = sw.register("./sw.js");
        }
    }
    auto();
    let _ = set_interval_with_handle(auto, std::time::Duration::from_secs(3600));
}

/// Réponse à « Rechercher automatiquement les mises à jour toutes les 24 h ? » (dialogue ou section Mise à jour).
pub fn set_auto(on: bool) {
    ls_set(AUTO_KEY, if on { "1" } else { "0" });
    set(|m| m.auto = Some(on));
    if on {
        auto();
    }
}

/// Libellé du bouton principal selon le mode et l'avancement.
pub fn button_label(m: &Maj) -> String {
    match (m.install, m.etape.as_deref()) {
        (Some(p), Some("telechargement")) if p >= 0 => tp("Téléchargement… {p} %", &[("p", p.to_string())]),
        (Some(_), Some("telechargement")) => t("Téléchargement…"),
        (Some(_), Some("verification")) => t("Vérification SHA-256…"),
        (Some(_), _) => t("Installation…"),
        (None, _) => match action(m) {
            Action::Recharger => t("Recharger"),
            Action::Installer => t("Télécharger et installer"),
            Action::Page => t("Ouvrir la page de la version"),
        },
    }
}

/// Étape en cours, sans pourcentage (annoncée par les lecteurs d'écran à chaque changement d'étape).
pub fn step_label(m: &Maj) -> String {
    match (m.install, m.etape.as_deref()) {
        (None, _) => String::new(),
        (Some(_), Some("telechargement")) => t("Téléchargement…"),
        (Some(_), Some("verification")) => t("Vérification SHA-256…"),
        (Some(_), _) => t("Installation…"),
    }
}

/// Texte « version disponible ».
pub fn available_text(v: &str) -> String {
    if v.is_empty() {
        t("Une nouvelle version de kabel est prête.")
    } else {
        tp("kabel {v} est disponible (version actuelle {a}).", &[("v", v.to_string()), ("a", VERSION.to_string())])
    }
}
