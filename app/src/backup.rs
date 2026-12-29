// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sauvegarde de l'application (fichier `.kbak` v1, norme commune des applis) : **tout l'état** de kabel, distinct
//! de l'export des modèles (fichier de configuration `kabel/1`).
//!
//! Contenu : les trois magasins IndexedDB (`templates`, `history`, `settings` : modèles personnels, historique,
//! réglages, valeurs saisies), toutes les clés `kabel.*` du localStorage (langue, thème, mises à jour, dernière
//! imprimante…), le lot en cours (en mémoire) et, dans l'appli installée, les réglages de la sauvegarde planifiée
//! (ajoutés côté Tauri). Restauration : contrôles et aperçu, sauvegarde préalable de l'état courant, remplacement
//! de chaque magasin en une transaction, puis rechargement de l'interface.

use crate::idb;
use crate::platform::{self, invoke, is_tauri, js_error_text, window};
use crate::state::{app, Batch};
use kabel_core::kbak::{self, Entry, Meta, Opened};
use kabel_core::types::Values;
use leptos::prelude::{GetUntracked, Update};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

pub const APP: &str = "kabel";
/// Préfixe des clés localStorage de kabel.
const LS_PREFIX: &str = "kabel.";
/// Lot à reprendre après le rechargement qui suit une restauration (sessionStorage).
const BATCH_AFTER_RELOAD: &str = "kabel.restauration.lot";
pub const STORES: [&str; 3] = [idb::TEMPLATES, idb::HISTORY, idb::SETTINGS];
const LS_ENTRY: &str = "data/localstorage.json";
const BATCH_ENTRY: &str = "data/session/batch.json";
pub const CONFIG_ENTRY: &str = "data/backup-settings.json";
/// Nom d'hôte des sauvegardes de la PWA (le navigateur ne donne pas le nom du poste).
const WEB_HOST: &str = "web";

fn store_entry(store: &str) -> String {
    format!("data/indexeddb/{store}.json")
}

#[derive(Serialize, Deserialize)]
struct BatchJson {
    template_id: String,
    rows: Vec<Values>,
}

/// Date-heure locale ISO 8601 avec décalage (`2026-12-26T10:00:00+01:00`).
pub fn local_iso_now() -> String {
    let d = js_sys::Date::new_0();
    let off = -(d.get_timezone_offset() as i32);
    let sign = if off >= 0 { '+' } else { '-' };
    let off = off.abs();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes(),
        d.get_seconds(),
        off / 60,
        off % 60
    )
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    window().crypto().map_err(|e| js_error_text(&e))?.get_random_values_with_u8_array(&mut b).map_err(|e| js_error_text(&e))?;
    Ok(b)
}

// ---------------------------------------------------------------------------------------------------------------
// collecte

/// Tout l'état de kabel, élément par élément (JSON UTF-8).
pub async fn collect() -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    for s in STORES {
        let rows = idb::dump(s).await?;
        let list: Vec<Value> = rows.into_iter().map(|(k, v)| json!({ "key": k, "value": v })).collect();
        out.push(Entry::new(&store_entry(s), serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?));
    }
    let mut ls = serde_json::Map::new();
    if let Some(st) = window().local_storage().ok().flatten() {
        let n = st.length().unwrap_or(0);
        for i in 0..n {
            if let Some(k) = st.key(i).ok().flatten().filter(|k| k.starts_with(LS_PREFIX)) {
                if let Some(v) = st.get_item(&k).ok().flatten() {
                    ls.insert(k, Value::String(v));
                }
            }
        }
    }
    out.push(Entry::new(LS_ENTRY, serde_json::to_vec_pretty(&Value::Object(ls)).map_err(|e| e.to_string())?));
    let b = app().batch.get_untracked();
    let bj = BatchJson { template_id: b.template_id, rows: b.rows };
    out.push(Entry::new(BATCH_ENTRY, serde_json::to_vec_pretty(&bj).map_err(|e| e.to_string())?));
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------
// aperçu

/// Ce que contient une sauvegarde ouverte (aperçu avant restauration).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub app: String,
    pub version: String,
    pub created: String,
    pub host: String,
    pub templates: usize,
    pub history: usize,
    pub settings: bool,
    pub local_keys: usize,
    pub batch_rows: usize,
    pub schedule: bool,
    pub files: usize,
    pub bytes: u64,
}

fn rows_of(o: &Opened, store: &str) -> Result<Vec<(Value, Value)>, String> {
    let p = store_entry(store);
    let Some(e) = o.entry(&p) else { return Ok(Vec::new()) };
    let v: Vec<Value> = serde_json::from_slice(&e.data).map_err(|x| format!("{p} : {x}"))?;
    v.into_iter()
        .map(|r| {
            let k = r.get("key").cloned().ok_or_else(|| format!("{p} : clé absente"))?;
            let val = r.get("value").cloned().ok_or_else(|| format!("{p} : valeur absente"))?;
            Ok((k, val))
        })
        .collect()
}

fn local_of(o: &Opened) -> Result<serde_json::Map<String, Value>, String> {
    match o.entry(LS_ENTRY) {
        None => Ok(serde_json::Map::new()),
        Some(e) => match serde_json::from_slice::<Value>(&e.data).map_err(|x| format!("{LS_ENTRY} : {x}"))? {
            Value::Object(m) => Ok(m.into_iter().filter(|(k, v)| k.starts_with(LS_PREFIX) && v.is_string()).collect()),
            _ => Err(format!("{LS_ENTRY} : objet attendu")),
        },
    }
}

fn batch_of(o: &Opened) -> Result<Option<BatchJson>, String> {
    o.entry(BATCH_ENTRY).map(|e| serde_json::from_slice::<BatchJson>(&e.data).map_err(|x| format!("{BATCH_ENTRY} : {x}"))).transpose()
}

/// Aperçu (et contrôle que chaque élément connu se relit).
pub fn preview(o: &Opened) -> Result<Preview, String> {
    let settings = rows_of(o, idb::SETTINGS)?;
    Ok(Preview {
        app: o.header.app.clone(),
        version: o.header.version.clone(),
        created: o.header.created.clone(),
        host: o.header.host.clone(),
        templates: rows_of(o, idb::TEMPLATES)?.len(),
        history: rows_of(o, idb::HISTORY)?.len(),
        settings: !settings.is_empty(),
        local_keys: local_of(o)?.len(),
        batch_rows: batch_of(o)?.map(|b| b.rows.len()).unwrap_or(0),
        schedule: o.entry(CONFIG_ENTRY).is_some(),
        files: o.entries.len(),
        bytes: o.entries.iter().map(|e| e.data.len() as u64).sum(),
    })
}

/// Ouvre et vérifie un fichier `.kbak` (appli, version ≤ installée, phrase, intégrité) ; message traduit.
pub fn open(bytes: &[u8], passphrase: &str) -> Result<Opened, String> {
    let o = kbak::open(bytes, passphrase, APP, crate::update::VERSION).map_err(|e| e.msg().text(crate::i18n::lang()))?;
    preview(&o)?;
    Ok(o)
}

// ---------------------------------------------------------------------------------------------------------------
// restauration

/// Remplace tout l'état par celui de la sauvegarde puis recharge l'interface.
pub async fn apply(o: &Opened) -> Result<(), String> {
    // tout relire avant d'écrire quoi que ce soit
    let mut stores = Vec::new();
    for s in STORES {
        stores.push((s, rows_of(o, s)?));
    }
    let local = local_of(o)?;
    let batch = batch_of(o)?;
    for (s, rows) in stores {
        idb::replace_all(s, &rows, s == idb::SETTINGS).await?;
    }
    if let Some(st) = window().local_storage().ok().flatten() {
        let n = st.length().unwrap_or(0);
        let old: Vec<String> = (0..n).filter_map(|i| st.key(i).ok().flatten()).filter(|k| k.starts_with(LS_PREFIX)).collect();
        for k in old {
            let _ = st.remove_item(&k);
        }
        for (k, v) in &local {
            st.set_item(k, v.as_str().unwrap_or_default()).map_err(|e| js_error_text(&e))?;
        }
    }
    if let (Some(b), Some(ss)) = (batch, window().session_storage().ok().flatten()) {
        let _ = ss.set_item(BATCH_AFTER_RELOAD, &serde_json::to_string(&b).unwrap_or_default());
    }
    if is_tauri() {
        if let Some(e) = o.entry(CONFIG_ENTRY) {
            let text = String::from_utf8(e.data.clone()).map_err(|_| CONFIG_ENTRY.to_string())?;
            invoke("backup_restore_config", json!({ "text": text })).await?;
        }
    }
    let _ = window().location().reload();
    Ok(())
}

/// Au démarrage : lot repris après une restauration.
pub fn take_restored_batch() -> Option<Batch> {
    let ss = window().session_storage().ok().flatten()?;
    let raw = ss.get_item(BATCH_AFTER_RELOAD).ok().flatten()?;
    let _ = ss.remove_item(BATCH_AFTER_RELOAD);
    let b: BatchJson = serde_json::from_str(&raw).ok()?;
    Some(Batch { template_id: b.template_id, rows: b.rows })
}

// ---------------------------------------------------------------------------------------------------------------
// PWA : fichier téléchargé

/// Construit le fichier `.kbak` dans le navigateur : (nom, octets).
pub async fn build_file(passphrase: &str) -> Result<(String, Vec<u8>), String> {
    let entries = collect().await?;
    let created = local_iso_now();
    let meta = Meta { app: APP.into(), version: crate::update::VERSION.into(), created: created.clone(), host: WEB_HOST.into(), mtime: (platform::now_ms() / 1000.0) as u64 };
    let bytes = kbak::create(&meta, passphrase, &entries, random::<16>()?, random::<12>()?).map_err(|e| e.msg().text(crate::i18n::lang()))?;
    let name = kbak::file_name(APP, WEB_HOST, &created, crate::update::VERSION).ok_or("date")?;
    Ok((name, bytes))
}

/// Fichier `.kbak` choisi par l'utilisateur : (nom, octets). `None` si rien n'est choisi.
pub async fn pick_file() -> Option<Result<(String, Vec<u8>), String>> {
    let input: web_sys::HtmlInputElement = platform::document().create_element("input").ok()?.unchecked_into();
    input.set_type("file");
    input.set_accept(".kbak,application/octet-stream");
    let (tx, rx) = futures::channel::oneshot::channel::<Option<web_sys::File>>();
    let tx = std::rc::Rc::new(std::cell::RefCell::new(Some(tx)));
    let inp = input.clone();
    let cb = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
        let f = inp.files().and_then(|l| l.get(0));
        if let Some(tx) = tx.borrow_mut().take() {
            let _ = tx.send(f);
        }
    });
    input.set_onchange(Some(cb.as_ref().unchecked_ref()));
    cb.forget();
    input.click();
    let file = rx.await.ok()??;
    if file.size() > kbak::MAX_BYTES as f64 {
        return Some(Err(kbak::Error::TooBig.msg().text(crate::i18n::lang())));
    }
    let buf = match JsFuture::from(file.array_buffer()).await {
        Ok(b) => b,
        Err(e) => return Some(Err(js_error_text(&e))),
    };
    Some(Ok((file.name(), js_sys::Uint8Array::new(&buf).to_vec())))
}

// ---------------------------------------------------------------------------------------------------------------
// appli installée (commandes Tauri de src-tauri/src/backup.rs)

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dir: String,
    pub retention: usize,
    pub on_start: bool,
    pub daily: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Status {
    pub last_ok: Option<String>,
    pub last_file: Option<String>,
    pub last_error_at: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Info {
    pub config: Config,
    pub status: Status,
    pub default_dir: String,
    pub dir: String,
    pub host: String,
    pub has_passphrase: bool,
    pub platform: String,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Listed {
    pub name: String,
    pub size: u64,
    pub app: Option<String>,
    pub version: Option<String>,
    pub created: Option<String>,
    pub host: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct RunResult {
    pub file: String,
    pub name: String,
    pub removed: Vec<String>,
    pub size: u64,
}

fn de<T: for<'d> Deserialize<'d>>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}

pub async fn info() -> Result<Info, String> {
    de(invoke("backup_info", json!({})).await?)
}

pub async fn set_config(c: &Config) -> Result<(), String> {
    invoke("backup_set_config", json!({ "config": c })).await.map(|_| ())
}

pub async fn set_passphrase(p: &str) -> Result<(), String> {
    invoke("backup_set_passphrase", json!({ "passphrase": p })).await.map(|_| ())
}

pub async fn test_destination(dir: &str) -> Result<String, String> {
    de(invoke("backup_test", json!({ "dir": dir })).await?)
}

/// Sauvegarde dans la destination ; `passphrase` vide = phrase gardée (sauvegardes planifiées) ; `prune` = appliquer
/// la rétention (faux pour la sauvegarde préalable à une restauration).
pub async fn run(passphrase: &str, prune: bool) -> Result<RunResult, String> {
    let entries: Vec<Value> = collect()
        .await?
        .into_iter()
        .map(|e| json!({ "path": e.path, "text": String::from_utf8_lossy(&e.data) }))
        .collect();
    let p = (!passphrase.is_empty()).then_some(passphrase);
    de(invoke("backup_run", json!({ "entries": entries, "created": local_iso_now(), "passphrase": p, "prune": prune })).await?)
}

pub async fn list() -> Result<Vec<Listed>, String> {
    de(invoke("backup_list", json!({})).await?)
}

pub async fn read(name: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let s: String = de(invoke("backup_read", json!({ "name": name })).await?)?;
    base64::engine::general_purpose::STANDARD.decode(s).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------------------------------------------
// planification (appli installée) : au démarrage et toutes les 24 h tant que l'appli tourne

/// Délai entre deux contrôles de la sauvegarde quotidienne.
const CHECK_MS: u32 = 15 * 60 * 1000;
const DAY_MS: f64 = 24.0 * 3600.0 * 1000.0;

fn ms_of(iso: &str) -> Option<f64> {
    let t = js_sys::Date::new(&iso.into()).get_time();
    (!t.is_nan()).then_some(t)
}

/// Lance la planification (appli installée seulement). Échec = toast + dernier échec visible dans la vue.
pub fn start_schedule() {
    if !is_tauri() {
        return;
    }
    leptos::task::spawn_local(async {
        if let Ok(i) = info().await {
            if i.has_passphrase && i.config.on_start {
                scheduled_run().await;
            }
        }
        loop {
            platform::sleep(CHECK_MS).await;
            let Ok(i) = info().await else { continue };
            if !(i.has_passphrase && i.config.daily) {
                continue;
            }
            let last = i.status.last_ok.as_deref().and_then(ms_of).unwrap_or(0.0);
            let failed_recently = i.status.last_error_at.as_deref().and_then(ms_of).is_some_and(|t| platform::now_ms() - t < 3600.0 * 1000.0);
            if platform::now_ms() - last >= DAY_MS && !failed_recently {
                scheduled_run().await;
            }
        }
    });
}

async fn scheduled_run() {
    use crate::i18n::tp;
    use crate::state::{toast, ToastKind};
    match run("", true).await {
        Ok(_) => app().backup_tick.update(|n| *n += 1),
        Err(e) => {
            app().backup_tick.update(|n| *n += 1);
            toast(ToastKind::Err, tp("Sauvegarde planifiée impossible : {e}", &[("e", e)]));
        }
    }
}
