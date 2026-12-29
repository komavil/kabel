// SPDX-License-Identifier: AGPL-3.0-or-later
//! État de l'application : signaux Leptos partagés par toutes les vues (modèles, réglages, valeurs saisies, lot,
//! imprimante, toasts, dialogues, mises à jour) et enregistrement dans IndexedDB.

use crate::i18n::{t, tp};
use crate::idb;
use crate::model::{self, Settings};
use crate::platform::{self, js_error_text};
use kabel_core::fields::example_values;
use kabel_core::templates::builtin_templates;
use kabel_core::types::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Vues (routes `#/…`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Label,
    Batch,
    Templates,
    Editor,
    History,
    About,
    /// Ports et flux réseau (ouverte depuis À propos).
    Ports,
    /// Sauvegarde de l'application (ouverte depuis À propos).
    Backup,
    /// Mise à jour (ouverte depuis À propos ou le bandeau « version disponible »).
    Update,
}

impl Route {
    pub fn from_hash(h: &str) -> Route {
        let p = h.trim_start_matches('#').trim_start_matches('/');
        let p = p.split(['?', '/']).next().unwrap_or("");
        match p {
            "lot" => Route::Batch,
            "modeles" => Route::Templates,
            "editeur" => Route::Editor,
            "historique" => Route::History,
            "apropos" => Route::About,
            "ports" => Route::Ports,
            "sauvegarde" => Route::Backup,
            "maj" => Route::Update,
            _ => Route::Label,
        }
    }

    pub fn hash(self) -> &'static str {
        match self {
            Route::Label => "#/etiquette",
            Route::Batch => "#/lot",
            Route::Templates => "#/modeles",
            Route::Editor => "#/editeur",
            Route::History => "#/historique",
            Route::About => "#/apropos",
            Route::Ports => "#/ports",
            Route::Backup => "#/sauvegarde",
            Route::Update => "#/maj",
        }
    }
}

/// État de la liaison avec l'imprimante.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// PWA sans Web Bluetooth (Firefox, Safari, HTTP).
    NoBluetooth,
    Disconnected,
    Connecting,
    Connected,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrinterState {
    pub link: Link,
    /// Nom Bluetooth de l'appareil.
    pub name: String,
    /// Modèle (« D110 ») d'après l'identifiant renvoyé.
    pub model: Option<String>,
    /// Tâche d'impression détectée (niimbluelib `getPrintTaskType`).
    pub task: Option<String>,
    pub battery: Option<u8>,
    pub head_px: u32,
    pub density_min: u8,
    pub density_max: u8,
    pub density_default: u8,
}

impl Default for PrinterState {
    fn default() -> Self {
        PrinterState {
            link: Link::Disconnected,
            name: String::new(),
            model: None,
            task: None,
            battery: None,
            head_px: kabel_core::formats::D110_HEAD_PX,
            density_min: 1,
            density_max: 3,
            density_default: 2,
        }
    }
}

impl PrinterState {
    pub fn connected(&self) -> bool {
        self.link == Link::Connected
    }
    /// Nom court affiché : modèle, sinon nom Bluetooth.
    pub fn label(&self) -> String {
        self.model.clone().unwrap_or_else(|| self.name.clone())
    }
}

/// Impression en cours : texte et pourcentage, et l'endroit qui l'a lancée (pour afficher la progression au bon
/// endroit).
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub text: String,
    pub pct: u32,
    /// Pages terminées / total (barre du haut : « impression 3/12 »).
    pub done: u32,
    pub total: u32,
    pub origin: Origin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Label,
    Increment,
    Batch,
    History(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Ok,
    Warn,
    Err,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub text: String,
}

/// Dialogues de confirmation (actions destructives).
#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    DeleteTemplate { id: String, name: String },
    ClearHistory { n: usize },
    CloseEditor,
}

/// Lot : une étiquette par ligne, pour un modèle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Batch {
    pub template_id: String,
    pub rows: Vec<Values>,
}

/// Modèle en cours d'édition.
#[derive(Clone, Debug, PartialEq)]
pub struct Editing {
    pub tpl: Template,
    /// Nouveau modèle (format déplié) ou copie d'un modèle fourni.
    pub is_new: bool,
    pub dirty: bool,
    pub selected: Option<usize>,
    pub zone: Zone,
    pub name_error: bool,
}

/// État des mises à jour (comme `EtatMaj` de kabel 1.x).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maj {
    /// Recherche automatique acceptée (`kabel.maj.auto` = "1" / "0") ; `None` = pas encore demandé.
    pub auto: Option<bool>,
    /// « web », « installee », « portable », « android ».
    pub mode: Option<String>,
    pub last: Option<f64>,
    pub busy: bool,
    /// Version disponible ; `Some("")` pour la PWA (nouvelle version prête, numéro inconnu).
    pub available: Option<String>,
    /// Installation : `Some(p)` en %, `Some(-1)` inconnu.
    pub install: Option<i32>,
    /// Étape de « Télécharger et installer » : « telechargement », « verification », « installation ».
    pub etape: Option<String>,
    /// Dernière version publiée sur GitHub (appli installée ; absente pour la PWA).
    pub release: Option<kabel_core::maj::Release>,
    /// Message de réussite (Android : installateur du système ouvert).
    pub info: Option<String>,
    pub error: Option<String>,
}

/// Tous les signaux partagés.
#[derive(Clone, Copy)]
pub struct App {
    pub route: RwSignal<Route>,
    pub ready: RwSignal<bool>,
    pub templates: RwSignal<Vec<Template>>,
    pub settings: RwSignal<Settings>,
    pub values: RwSignal<BTreeMap<String, Values>>,
    pub batch: RwSignal<Batch>,
    pub printer: RwSignal<PrinterState>,
    pub progress: RwSignal<Option<Progress>>,
    pub toasts: RwSignal<Vec<Toast>>,
    pub confirm: RwSignal<Option<Confirm>>,
    pub picker_open: RwSignal<bool>,
    pub printer_pop: RwSignal<bool>,
    pub maj: RwSignal<Maj>,
    pub maj_hidden: RwSignal<Option<String>>,
    pub fatal: RwSignal<Option<String>>,
    pub history: RwSignal<Vec<HistoryEntry>>,
    pub history_error: RwSignal<Option<String>>,
    pub editing: RwSignal<Option<Editing>>,
    /// Champ de la vue Étiquette à atteindre (toucher l'aperçu, ouvrir depuis l'historique).
    pub focus_field: RwSignal<Option<String>>,
    /// Largeur d'écran < 720 px (mise en page téléphone).
    pub mobile: RwSignal<bool>,
    /// Incrémenté à chaque sauvegarde planifiée (la vue Sauvegarde relit l'état).
    pub backup_tick: RwSignal<u64>,
}

static APP: OnceLock<App> = OnceLock::new();

pub fn app() -> App {
    *APP.get_or_init(|| App {
        route: RwSignal::new(Route::Label),
        ready: RwSignal::new(false),
        templates: RwSignal::new(builtin_templates(crate::i18n::lang())),
        settings: RwSignal::new(Settings::default()),
        values: RwSignal::new(BTreeMap::new()),
        batch: RwSignal::new(Batch::default()),
        printer: RwSignal::new(PrinterState::default()),
        progress: RwSignal::new(None),
        toasts: RwSignal::new(Vec::new()),
        confirm: RwSignal::new(None),
        picker_open: RwSignal::new(false),
        printer_pop: RwSignal::new(false),
        maj: RwSignal::new(Maj::default()),
        maj_hidden: RwSignal::new(None),
        fatal: RwSignal::new(None),
        history: RwSignal::new(Vec::new()),
        history_error: RwSignal::new(None),
        editing: RwSignal::new(None),
        focus_field: RwSignal::new(None),
        mobile: RwSignal::new(false),
        backup_tick: RwSignal::new(0),
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Toasts

thread_local! {
    static NEXT_TOAST: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

/// Message en bas de l'écran : 4,5 s (info, succès), 8 s (avertissement, erreur).
pub fn toast(kind: ToastKind, text: impl Into<String>) {
    let text = text.into();
    if text.is_empty() {
        return;
    }
    let id = NEXT_TOAST.with(|c| {
        let v = c.get();
        c.set(v + 1);
        v
    });
    let a = app();
    a.toasts.update(|l| {
        l.push(Toast { id, kind, text });
        if l.len() > 4 {
            l.remove(0);
        }
    });
    let ms = match kind {
        ToastKind::Info | ToastKind::Ok => 4500,
        ToastKind::Warn | ToastKind::Err => 8000,
    };
    set_timeout(move || a.toasts.update(|l| l.retain(|x| x.id != id)), std::time::Duration::from_millis(ms));
}

// ---------------------------------------------------------------------------------------------------------------
// Navigation

pub fn go(r: Route) {
    let loc = platform::window().location();
    if Route::from_hash(&loc.hash().unwrap_or_default()) != r || app().route.get_untracked() != r {
        let _ = loc.set_hash(r.hash());
    }
    app().route.set(r);
    platform::window().scroll_to_with_x_and_y(0.0, 0.0);
}

// ---------------------------------------------------------------------------------------------------------------
// Modèles, valeurs

pub fn template_by_id(id: &str) -> Option<Template> {
    app().templates.with_untracked(|l| l.iter().find(|t| t.id == id).cloned())
}

/// Modèle courant (réactif).
pub fn current() -> Template {
    let a = app();
    let id = a.settings.with(|s| s.current_id.clone());
    a.templates.with(|l| l.iter().find(|t| t.id == id).or_else(|| l.first()).cloned()).expect("au moins un modèle fourni")
}

pub fn current_untracked() -> Template {
    untrack(current)
}

/// Valeurs saisies pour un modèle (exemples pour les champs jamais remplis), comme `valuesFor` en 1.x.
pub fn values_for(t: &Template) -> Values {
    let mut v = example_values(t);
    app().values.with(|m| {
        if let Some(saved) = m.get(&t.id) {
            for (k, x) in saved {
                v.insert(k.clone(), x.clone());
            }
        }
    });
    v
}

pub fn set_value(tpl_id: &str, key: &str, value: String) {
    let t = template_by_id(tpl_id);
    let a = app();
    a.values.update(|m| {
        let base = match (m.get(tpl_id), &t) {
            (Some(v), _) => v.clone(),
            (None, Some(t)) => example_values(t),
            (None, None) => Values::new(),
        };
        let mut v = base;
        v.insert(key.to_string(), value);
        m.insert(tpl_id.to_string(), v);
    });
    save_values();
}

/// Recharge des valeurs (historique, lot) et sélectionne le modèle.
pub fn load_values(t: &Template, v: &Values) {
    let a = app();
    a.values.update(|m| {
        m.insert(t.id.clone(), v.clone());
    });
    a.settings.update(|s| s.current_id = t.id.clone());
    save_values();
    save_settings();
}

pub fn select_template(id: &str) {
    app().settings.update(|s| s.current_id = id.to_string());
    save_settings();
}

/// Densité effective : réglage borné par le modèle d'imprimante (défaut du modèle si non choisie).
pub fn density() -> u8 {
    let a = app();
    let p = a.printer.get_untracked();
    let d = a.settings.with_untracked(|s| s.density).unwrap_or(f64::from(p.density_default));
    kabel_core::niimbot::protocol::clamp_density(d, p.density_min, p.density_max)
}

/// [`density`] réactive (fenêtre Imprimante, panneau Impression).
pub fn density_tracked() -> u8 {
    let a = app();
    let (min, max, def) = a.printer.with(|p| (p.density_min, p.density_max, p.density_default));
    let d = a.settings.with(|s| s.density).unwrap_or(f64::from(def));
    kabel_core::niimbot::protocol::clamp_density(d, min, max)
}

// ---------------------------------------------------------------------------------------------------------------
// Enregistrement

fn storage_error(e: String) {
    toast(ToastKind::Err, tp("Stockage local indisponible : {e}", &[("e", e)]));
}

pub fn save_settings() {
    let s = app().settings.get_untracked();
    spawn_local(async move {
        if let Err(e) = idb::put(idb::SETTINGS, &serde_json::to_value(&s).unwrap_or_default(), Some("settings")).await {
            storage_error(e);
        }
    });
}

pub fn save_values() {
    let v = app().values.get_untracked();
    spawn_local(async move {
        if let Err(e) = idb::put(idb::SETTINGS, &serde_json::to_value(&v).unwrap_or_default(), Some("values")).await {
            storage_error(e);
        }
    });
}

/// Trie : modèles fournis d'abord (ordre d'origine), puis modèles personnels par nom (comme 1.x).
pub fn set_templates(user: Vec<Template>) {
    let lang = crate::i18n::lang();
    let mut user = user;
    let locale = lang.locale().to_string();
    user.sort_by(|a, b| compare_names(&a.name, &b.name, &locale));
    let mut all = builtin_templates(lang);
    all.extend(user);
    app().templates.set(all);
}

fn compare_names(a: &str, b: &str, locale: &str) -> std::cmp::Ordering {
    let r = js_sys::JsString::from(a).locale_compare(b, &js_sys::Array::of1(&locale.into()), &js_sys::Object::new());
    r.cmp(&0)
}

pub fn user_templates() -> Vec<Template> {
    app().templates.with_untracked(|l| l.iter().filter(|t| t.builtin != Some(true)).cloned().collect())
}

pub async fn save_template(t: Template) -> Result<(), String> {
    let mut t = t;
    t.builtin = None;
    idb::put(idb::TEMPLATES, &serde_json::to_value(&t).map_err(|e| e.to_string())?, None).await?;
    let mut user: Vec<Template> = user_templates().into_iter().filter(|x| x.id != t.id).collect();
    user.push(t);
    set_templates(user);
    Ok(())
}

pub async fn delete_template(id: &str) -> Result<(), String> {
    idb::delete_str(idb::TEMPLATES, id).await?;
    let user: Vec<Template> = user_templates().into_iter().filter(|x| x.id != id).collect();
    set_templates(user);
    let a = app();
    if a.settings.with_untracked(|s| s.current_id == id) {
        let first = a.templates.with_untracked(|l| l[0].id.clone());
        select_template(&first);
    }
    Ok(())
}

pub async fn reload_history() {
    let a = app();
    match idb::get_all(idb::HISTORY).await {
        Ok(list) => {
            let (h, _bad) = model::history_from_json(&list);
            a.history.set(h);
            a.history_error.set(None);
        }
        Err(e) => a.history_error.set(Some(e)),
    }
}

pub async fn add_history(e: HistoryEntry) -> Result<(), String> {
    idb::add(idb::HISTORY, &serde_json::to_value(&e).map_err(|x| x.to_string())?).await?;
    let all = idb::get_all(idb::HISTORY).await?;
    let (h, _) = model::history_from_json(&all);
    for old in h.iter().skip(model::HISTORY_MAX) {
        if let Some(id) = old.id {
            idb::delete_num(idb::HISTORY, id).await?;
        }
    }
    reload_history().await;
    Ok(())
}

/// Chargement au démarrage : modèles personnels, réglages, valeurs, historique (base IndexedDB de kabel 1.x).
pub async fn load() {
    let a = app();
    let mut errors: Vec<String> = Vec::new();
    let user = match idb::get_all(idb::TEMPLATES).await {
        Ok(list) => {
            let (ok, bad) = model::templates_from_json(&list);
            if bad > 0 {
                toast(ToastKind::Warn, tp("{n} modèle(s) illisible(s) ignoré(s).", &[("n", bad.to_string())]));
            }
            ok
        }
        Err(e) => {
            errors.push(e);
            Vec::new()
        }
    };
    match idb::get(idb::SETTINGS, "settings").await {
        Ok(v) => a.settings.set(Settings::from_json(&v)),
        Err(e) => errors.push(e),
    }
    match idb::get(idb::SETTINGS, "values").await {
        Ok(v) => a.values.set(model::values_from_json(&v)),
        Err(e) => errors.push(e),
    }
    set_templates(user);
    let cur = a.settings.with_untracked(|s| s.current_id.clone());
    if template_by_id(&cur).is_none() {
        let first = a.templates.with_untracked(|l| l[0].id.clone());
        a.settings.update(|s| s.current_id = first);
    }
    reload_history().await;
    if let Some(b) = crate::backup::take_restored_batch() {
        a.batch.set(b);
    }
    if let Some(e) = errors.into_iter().next() {
        a.fatal.set(Some(tp("Stockage local indisponible : {e}", &[("e", e)])));
    }
    a.ready.set(true);
}

/// Texte d'erreur d'une valeur JavaScript.
pub fn err_text(e: &wasm_bindgen::JsValue) -> String {
    js_error_text(e)
}

/// « 3 étiquettes », etc. (forme simple du français de kabel : « étiquette(s) »).
pub fn n_copies(n: usize) -> String {
    if n == 1 {
        t("1 copie")
    } else {
        tp("{n} copies", &[("n", n.to_string())])
    }
}

pub fn n_labels(n: usize) -> String {
    if n == 1 {
        t("1 étiquette")
    } else {
        tp("{n} étiquettes", &[("n", n.to_string())])
    }
}
