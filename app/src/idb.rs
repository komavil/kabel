// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stockage local IndexedDB, **le même que kabel 1.x** (base « kabel », version 1) : magasins `templates`
//! (clé `id`), `history` (clé `id` auto-incrémentée), `settings` (clés « settings » et « values »). Un utilisateur
//! qui passe de la 1.x à la 2.0 retrouve ses modèles, son historique et ses réglages ; rien ne sort de l'appareil.

use crate::platform::{from_json, js_error_text, to_json, window};
use futures::channel::oneshot;
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{IdbDatabase, IdbObjectStoreParameters, IdbOpenDbRequest, IdbRequest, IdbTransactionMode};

const DB_NAME: &str = "kabel";
const DB_VERSION: u32 = 1;
pub const TEMPLATES: &str = "templates";
pub const HISTORY: &str = "history";
pub const SETTINGS: &str = "settings";

thread_local! {
    static DB: RefCell<Option<IdbDatabase>> = const { RefCell::new(None) };
}

/// Attend le résultat d'une requête IndexedDB.
async fn done(req: &IdbRequest) -> Result<JsValue, String> {
    let (tx, rx) = oneshot::channel::<Result<JsValue, String>>();
    let tx = Rc::new(RefCell::new(Some(tx)));
    let (t1, t2) = (tx.clone(), tx);
    let r1 = req.clone();
    let ok = Closure::<dyn FnMut()>::new(move || {
        if let Some(s) = t1.borrow_mut().take() {
            let _ = s.send(r1.result().map_err(|e| js_error_text(&e)));
        }
    });
    let r2 = req.clone();
    let ko = Closure::<dyn FnMut()>::new(move || {
        if let Some(s) = t2.borrow_mut().take() {
            let e = r2.error().ok().flatten().map(|e| e.message()).unwrap_or_else(|| "IndexedDB".into());
            let _ = s.send(Err(e));
        }
    });
    req.set_onsuccess(Some(ok.as_ref().unchecked_ref()));
    req.set_onerror(Some(ko.as_ref().unchecked_ref()));
    let r = rx.await.unwrap_or_else(|_| Err("IndexedDB".into()));
    req.set_onsuccess(None);
    req.set_onerror(None);
    r
}

async fn db() -> Result<IdbDatabase, String> {
    if let Some(d) = DB.with(|d| d.borrow().clone()) {
        return Ok(d);
    }
    let factory = window().indexed_db().map_err(|e| js_error_text(&e))?.ok_or("IndexedDB indisponible")?;
    let open: IdbOpenDbRequest = factory.open_with_u32(DB_NAME, DB_VERSION).map_err(|e| js_error_text(&e))?;
    let o2 = open.clone();
    let upgrade = Closure::<dyn FnMut()>::new(move || {
        let Ok(res) = o2.result() else { return };
        let db: IdbDatabase = res.unchecked_into();
        let names = db.object_store_names();
        if !names.contains(TEMPLATES) {
            let p = IdbObjectStoreParameters::new();
            p.set_key_path(&"id".into());
            let _ = db.create_object_store_with_optional_parameters(TEMPLATES, &p);
        }
        if !names.contains(HISTORY) {
            let p = IdbObjectStoreParameters::new();
            p.set_key_path(&"id".into());
            p.set_auto_increment(true);
            let _ = db.create_object_store_with_optional_parameters(HISTORY, &p);
        }
        if !names.contains(SETTINGS) {
            let _ = db.create_object_store(SETTINGS);
        }
    });
    open.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    let res = done(&open).await;
    open.set_onupgradeneeded(None);
    let d: IdbDatabase = res?.unchecked_into();
    DB.with(|x| *x.borrow_mut() = Some(d.clone()));
    Ok(d)
}

async fn store(name: &str, write: bool) -> Result<web_sys::IdbObjectStore, String> {
    let d = db().await?;
    let mode = if write { IdbTransactionMode::Readwrite } else { IdbTransactionMode::Readonly };
    let tx = d.transaction_with_str_and_mode(name, mode).map_err(|e| js_error_text(&e))?;
    tx.object_store(name).map_err(|e| js_error_text(&e))
}

/// Tout le contenu d'un magasin (objets convertis en JSON).
pub async fn get_all(name: &str) -> Result<Vec<Value>, String> {
    let s = store(name, false).await?;
    let r = done(&s.get_all().map_err(|e| js_error_text(&e))?).await?;
    let arr: js_sys::Array = r.unchecked_into();
    Ok(arr.iter().map(|v| to_json(&v)).collect())
}

pub async fn get(name: &str, key: &str) -> Result<Value, String> {
    let s = store(name, false).await?;
    let r = done(&s.get(&key.into()).map_err(|e| js_error_text(&e))?).await?;
    Ok(to_json(&r))
}

/// Écrit un objet (clé dans l'objet : `templates`, `history`) ou sous une clé (`settings`).
pub async fn put(name: &str, value: &Value, key: Option<&str>) -> Result<(), String> {
    let s = store(name, true).await?;
    let v = from_json(value);
    let req = match key {
        Some(k) => s.put_with_key(&v, &k.into()),
        None => s.put(&v),
    }
    .map_err(|e| js_error_text(&e))?;
    done(&req).await.map(|_| ())
}

/// Ajoute une entrée à clé auto-incrémentée ; renvoie la clé.
pub async fn add(name: &str, value: &Value) -> Result<u64, String> {
    let s = store(name, true).await?;
    let r = done(&s.add(&from_json(value)).map_err(|e| js_error_text(&e))?).await?;
    Ok(r.as_f64().unwrap_or(0.0) as u64)
}

pub async fn delete_str(name: &str, key: &str) -> Result<(), String> {
    let s = store(name, true).await?;
    done(&s.delete(&key.into()).map_err(|e| js_error_text(&e))?).await.map(|_| ())
}

pub async fn delete_num(name: &str, key: u64) -> Result<(), String> {
    let s = store(name, true).await?;
    done(&s.delete(&JsValue::from_f64(key as f64)).map_err(|e| js_error_text(&e))?).await.map(|_| ())
}

pub async fn clear(name: &str) -> Result<(), String> {
    let s = store(name, true).await?;
    done(&s.clear().map_err(|e| js_error_text(&e))?).await.map(|_| ())
}

/// Tout un magasin avec ses clés : `(clé, valeur)` dans l'ordre des clés (sauvegarde de l'application).
pub async fn dump(name: &str) -> Result<Vec<(Value, Value)>, String> {
    let s = store(name, false).await?;
    let keys: js_sys::Array = done(&s.get_all_keys().map_err(|e| js_error_text(&e))?).await?.unchecked_into();
    let vals: js_sys::Array = done(&s.get_all().map_err(|e| js_error_text(&e))?).await?.unchecked_into();
    if keys.length() != vals.length() {
        return Err(format!("IndexedDB {name} : clés et valeurs différentes"));
    }
    Ok(keys.iter().zip(vals.iter()).map(|(k, v)| (to_json(&k), to_json(&v))).collect())
}

/// Remplace tout le contenu d'un magasin en **une seule transaction** (tout ou rien) : vidage puis écriture de
/// chaque ligne ; `out_of_line` = clé passée à part (magasin `settings`), sinon clé dans l'objet.
pub async fn replace_all(name: &str, rows: &[(Value, Value)], out_of_line: bool) -> Result<(), String> {
    let d = db().await?;
    let tx = d.transaction_with_str_and_mode(name, IdbTransactionMode::Readwrite).map_err(|e| js_error_text(&e))?;
    let s = tx.object_store(name).map_err(|e| js_error_text(&e))?;
    let (sender, rx) = oneshot::channel::<Result<(), String>>();
    let sender = Rc::new(RefCell::new(Some(sender)));
    let (s1, s2) = (sender.clone(), sender);
    let ok = Closure::<dyn FnMut()>::new(move || {
        if let Some(x) = s1.borrow_mut().take() {
            let _ = x.send(Ok(()));
        }
    });
    let t2 = tx.clone();
    let ko = Closure::<dyn FnMut()>::new(move || {
        if let Some(x) = s2.borrow_mut().take() {
            let e = t2.error().map(|e| e.message()).unwrap_or_else(|| "IndexedDB".into());
            let _ = x.send(Err(e));
        }
    });
    tx.set_oncomplete(Some(ok.as_ref().unchecked_ref()));
    tx.set_onerror(Some(ko.as_ref().unchecked_ref()));
    tx.set_onabort(Some(ko.as_ref().unchecked_ref()));
    let issue = (|| -> Result<(), String> {
        s.clear().map_err(|e| js_error_text(&e))?;
        for (k, v) in rows {
            if out_of_line {
                s.put_with_key(&from_json(v), &from_json(k)).map_err(|e| js_error_text(&e))?;
            } else {
                s.put(&from_json(v)).map_err(|e| js_error_text(&e))?;
            }
        }
        Ok(())
    })();
    if let Err(e) = issue {
        let _ = tx.abort();
        let _ = rx.await;
        return Err(e);
    }
    let r = rx.await.unwrap_or_else(|_| Err("IndexedDB".into()));
    tx.set_oncomplete(None);
    tx.set_onerror(None);
    tx.set_onabort(None);
    r
}
