// SPDX-License-Identifier: AGPL-3.0-or-later
//! Accès au navigateur et à Tauri depuis le WASM : stockage local, minuteries, fichiers, appels de commandes
//! Tauri (`window.__TAURI_INTERNALS__.invoke`) et canaux (`Channel` de `@tauri-apps/api/core`, refait ici).

use futures::channel::oneshot;
use js_sys::{Function, Promise, Reflect, JSON};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

pub fn window() -> web_sys::Window {
    web_sys::window().expect("window")
}

pub fn document() -> web_sys::Document {
    window().document().expect("document")
}

/// Vrai dans l'application installée (Tauri : Windows, Android), faux dans la PWA (`isTauri` de `@tauri-apps/api`).
pub fn is_tauri() -> bool {
    Reflect::get(&js_sys::global(), &"isTauri".into()).map(|v| v.is_truthy()).unwrap_or(false)
}

/// Texte d'une erreur JavaScript (Error, DOMException, chaîne, objet).
pub fn js_error_text(e: &JsValue) -> String {
    if let Some(s) = e.as_string() {
        return s;
    }
    if let Ok(m) = Reflect::get(e, &"message".into()) {
        if let Some(s) = m.as_string().filter(|s| !s.is_empty()) {
            return s;
        }
    }
    JSON::stringify(e).ok().and_then(|s| s.as_string()).unwrap_or_else(|| "?".into())
}

/// Nom d'une exception DOM (`NotFoundError`…), vide sinon.
pub fn js_error_name(e: &JsValue) -> String {
    e.dyn_ref::<web_sys::DomException>().map(|d| d.name()).unwrap_or_default()
}

/// Valeur JavaScript → JSON (`JSON.stringify` puis serde_json).
pub fn to_json(v: &JsValue) -> Value {
    if v.is_undefined() || v.is_null() {
        return Value::Null;
    }
    JSON::stringify(v).ok().and_then(|s| s.as_string()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

/// JSON → valeur JavaScript (objet simple, clonable dans IndexedDB).
pub fn from_json(v: &Value) -> JsValue {
    JSON::parse(&v.to_string()).unwrap_or(JsValue::NULL)
}

pub async fn sleep(ms: u32) {
    gloo_timers::future::TimeoutFuture::new(ms).await;
}

pub fn now_ms() -> f64 {
    js_sys::Date::now()
}

// ---------------------------------------------------------------------------------------------------------------
// localStorage

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

pub fn ls_get(key: &str) -> Option<String> {
    storage()?.get_item(key).ok().flatten()
}

pub fn ls_set(key: &str, value: &str) {
    if let Some(s) = storage() {
        // stockage interdit : la valeur n'est simplement pas retenue
        let _ = s.set_item(key, value);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Aléa, dates

/// Identifiant UUID v4 (aléa de `crypto.getRandomValues`).
pub fn new_id() -> String {
    let mut b = [0u8; 16];
    if let Ok(c) = window().crypto() {
        let _ = c.get_random_values_with_u8_array(&mut b);
    }
    kabel_core::templates::uuid_v4(b)
}

/// Date ISO de maintenant (`new Date().toISOString()`).
pub fn now_iso() -> String {
    js_sys::Date::new_0().to_iso_string().as_string().unwrap_or_default()
}

/// Date-heure locale courte (« 20/12/2026 10:42 ») d'une date ISO ou d'un nombre de millisecondes.
pub fn local_date(when: &JsValue, locale: &str) -> String {
    let d = js_sys::Date::new(when);
    if d.get_time().is_nan() {
        return when.as_string().unwrap_or_default();
    }
    let opts = js_sys::Object::new();
    let _ = Reflect::set(&opts, &"dateStyle".into(), &"short".into());
    let _ = Reflect::set(&opts, &"timeStyle".into(), &"short".into());
    d.to_locale_string(locale, &opts).as_string().unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------------------------
// Fichiers

/// Propose un fichier au téléchargement (lien `download` sur une URL d'objet, comme kabel 1.x).
pub fn download(name: &str, bytes: &[u8], mime: &str) {
    let arr = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&arr);
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime);
    let Ok(blob) = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts) else { return };
    download_blob(name, &blob);
}

pub fn download_blob(name: &str, blob: &web_sys::Blob) {
    let Ok(url) = web_sys::Url::create_object_url_with_blob(blob) else { return };
    if let Ok(a) = document().create_element("a") {
        let a: web_sys::HtmlAnchorElement = a.unchecked_into();
        a.set_href(&url);
        a.set_download(name);
        if let Some(body) = document().body() {
            let _ = body.append_child(&a);
            a.click();
            a.remove();
        }
    }
    let u = url.clone();
    leptos::prelude::set_timeout(move || {
        let _ = web_sys::Url::revoke_object_url(&u);
    }, std::time::Duration::from_secs(5));
}

/// Fichier choisi par l'utilisateur : (taille en octets, texte). `None` si rien n'est choisi.
pub async fn pick_text_file(accept: &str, max_bytes: f64) -> Option<Result<String, f64>> {
    let input: web_sys::HtmlInputElement = document().create_element("input").ok()?.unchecked_into();
    input.set_type("file");
    input.set_accept(accept);
    let (tx, rx) = oneshot::channel::<Option<web_sys::File>>();
    let tx = Rc::new(RefCell::new(Some(tx)));
    let inp = input.clone();
    let cb = Closure::<dyn FnMut()>::new(move || {
        let f = inp.files().and_then(|l| l.get(0));
        if let Some(tx) = tx.borrow_mut().take() {
            let _ = tx.send(f);
        }
    });
    input.set_onchange(Some(cb.as_ref().unchecked_ref()));
    cb.forget();
    input.click();
    let file = rx.await.ok()??;
    if file.size() > max_bytes {
        return Some(Err(file.size()));
    }
    let text = JsFuture::from(file.text()).await.ok()?.as_string()?;
    Some(Ok(text))
}

// ---------------------------------------------------------------------------------------------------------------
// Tauri

fn internals() -> Result<JsValue, String> {
    let v = Reflect::get(&window(), &"__TAURI_INTERNALS__".into()).map_err(|e| js_error_text(&e))?;
    if v.is_undefined() {
        return Err("Tauri absent".into());
    }
    Ok(v)
}

/// Commande Tauri (`invoke(cmd, args)` de `@tauri-apps/api/core`) ; erreur = texte renvoyé par la commande.
pub async fn invoke(cmd: &str, args: Value) -> Result<Value, String> {
    let int = internals()?;
    let f: Function = Reflect::get(&int, &"invoke".into()).map_err(|e| js_error_text(&e))?.unchecked_into();
    let p: Promise = f.call2(&int, &cmd.into(), &from_json(&args)).map_err(|e| js_error_text(&e))?.unchecked_into();
    let r = JsFuture::from(p).await.map_err(|e| js_error_text(&e))?;
    Ok(to_json(&r))
}

/// Canal de messages Rust → interface (`Channel` de `@tauri-apps/api/core`) : rappel enregistré par
/// `transformCallback`, messages remis dans l'ordre de leur indice. Passé en argument sous la forme
/// `"__CHANNEL__:<id>"`. Le rappel est retiré quand le canal est abandonné.
pub struct Channel {
    id: u32,
    _cb: Closure<dyn FnMut(JsValue)>,
}

struct Order {
    next: u64,
    pending: BTreeMap<u64, Value>,
    end: Option<u64>,
}

impl Channel {
    pub fn new(mut on_message: impl FnMut(Value) + 'static) -> Result<Channel, String> {
        let int = internals()?;
        let order = Rc::new(RefCell::new(Order { next: 0, pending: BTreeMap::new(), end: None }));
        let cb = Closure::<dyn FnMut(JsValue)>::new(move |raw: JsValue| {
            let raw = to_json(&raw);
            let index = raw.get("index").and_then(Value::as_u64).unwrap_or(0);
            let mut o = order.borrow_mut();
            if raw.get("end").is_some() {
                o.end = Some(index);
                return;
            }
            o.pending.insert(index, raw.get("message").cloned().unwrap_or(Value::Null));
            loop {
                let n = o.next;
                let Some(m) = o.pending.remove(&n) else { break };
                o.next += 1;
                on_message(m);
            }
        });
        let f: Function = Reflect::get(&int, &"transformCallback".into()).map_err(|e| js_error_text(&e))?.unchecked_into();
        let id = f.call2(&int, cb.as_ref(), &JsValue::FALSE).map_err(|e| js_error_text(&e))?.as_f64().unwrap_or(0.0) as u32;
        Ok(Channel { id, _cb: cb })
    }

    /// Valeur à passer en argument d'une commande.
    pub fn arg(&self) -> Value {
        Value::String(format!("__CHANNEL__:{}", self.id))
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        if let Ok(int) = internals() {
            if let Ok(f) = Reflect::get(&int, &"unregisterCallback".into()) {
                if let Some(f) = f.dyn_ref::<Function>() {
                    let _ = f.call1(&int, &JsValue::from(self.id));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Réseau (mises à jour : API GitHub seulement)

pub async fn fetch_json(url: &str) -> Result<Value, String> {
    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    init.set_cache(web_sys::RequestCache::NoStore);
    let headers = web_sys::Headers::new().map_err(|e| js_error_text(&e))?;
    headers.set("Accept", "application/vnd.github+json").map_err(|e| js_error_text(&e))?;
    init.set_headers(&headers);
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| js_error_text(&e))?;
    let resp: web_sys::Response = JsFuture::from(window().fetch_with_request(&req)).await.map_err(|e| js_error_text(&e))?.unchecked_into();
    if !resp.ok() {
        return Err(format!("GitHub HTTP {}", resp.status()));
    }
    let j = JsFuture::from(resp.json().map_err(|e| js_error_text(&e))?).await.map_err(|e| js_error_text(&e))?;
    Ok(to_json(&j))
}
