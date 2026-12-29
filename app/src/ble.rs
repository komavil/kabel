// SPDX-License-Identifier: AGPL-3.0-or-later
//! Transport Bluetooth basse énergie vers la caractéristique série des Niimbot.
//!
//! - **PWA** : Web Bluetooth (`navigator.bluetooth`, via web-sys) ; le navigateur affiche sa fenêtre de choix.
//! - **Appli installée** (Tauri, Windows / Android) : plugin `tauri-plugin-blec` 0.20.0 appelé par ses commandes
//!   (`plugin:blec|…`), comme le faisaient `@mnlphlp/plugin-blec` et `src/native-ble.ts` en 1.x ; WebView2 et la
//!   WebView Android n'ont pas Web Bluetooth.
//!
//! Le protocole (paquets, connexion, impression) est celui de `kabel_core::niimbot::protocol` : ce module ne fait
//! qu'écrire des octets (écriture sans réponse) et remonter les notifications.

use crate::i18n::t;
use crate::model::{is_niimbot_candidate, name_prefixes, sort_printers, FoundPrinter, NIIMBOT_CHARACTERISTIC, NIIMBOT_SERVICE};
use crate::platform::{invoke, js_error_name, js_error_text, ls_get, sleep, window, Channel};
use futures::channel::mpsc::UnboundedSender;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// Bits de propriétés GATT (Bluetooth Core, Characteristic Properties ; btleplug CharPropFlags).
const PROP_WRITE_WITHOUT_RESPONSE: u64 = 0x04;
const PROP_NOTIFY: u64 = 0x10;

/// Clé de la dernière imprimante utilisée (appli installée), la même qu'en 1.x.
pub const LAST_PRINTER_KEY: &str = "kabel.lastPrinter";

/// Web Bluetooth présent (Chrome / Edge en HTTPS) ?
pub fn web_bluetooth_available() -> bool {
    let nav = window().navigator();
    js_sys::Reflect::get(&nav, &"bluetooth".into()).ok().filter(|b| !b.is_undefined()).is_some_and(|b| {
        js_sys::Reflect::get(&b, &"requestDevice".into()).map(|f| f.is_function()).unwrap_or(false)
    })
}

/// Lien ouvert vers l'imprimante.
pub enum Link {
    Web(WebLink),
    Native(NativeLink),
}

pub struct WebLink {
    device: web_sys::BluetoothDevice,
    ch: web_sys::BluetoothRemoteGattCharacteristic,
    _on_value: Closure<dyn FnMut(web_sys::Event)>,
    _on_lost: Closure<dyn FnMut(web_sys::Event)>,
}

pub struct NativeLink {
    address: String,
    service: String,
    characteristic: String,
    _data: Channel,
    _lost: Channel,
}

/// Ce que le lien remonte : octets reçus, perte du lien.
pub struct Sinks {
    pub rx: UnboundedSender<Vec<u8>>,
    pub lost: Rc<dyn Fn()>,
}

impl Link {
    /// Écrit des octets (écriture sans réponse).
    pub async fn write(&self, data: &[u8]) -> Result<(), String> {
        match self {
            Link::Web(l) => l.ch.write_value_without_response_with_u8_slice(data).map_err(|e| js_error_text(&e))?.await.map(|_| ()).map_err(|e| js_error_text(&e)),
            Link::Native(l) => invoke(
                "plugin:blec|send",
                json!({ "address": l.address, "characteristic": l.characteristic, "data": data, "writeType": "withoutResponse", "service": l.service }),
            )
            .await
            .map(|_| ()),
        }
    }

    /// Ferme le lien (sans erreur si déjà fermé).
    pub async fn close(&self) {
        match self {
            Link::Web(l) => {
                if let Some(g) = l.device.gatt() {
                    g.disconnect();
                }
            }
            Link::Native(l) => {
                let _ = invoke("plugin:blec|unsubscribe", json!({ "address": l.address, "characteristic": l.characteristic, "service": l.service })).await;
                if invoke("plugin:blec|disconnect", json!({ "address": l.address })).await.is_err() {
                    let _ = invoke("plugin:blec|disconnect", json!({ "address": l.address })).await;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Web Bluetooth

/// Erreur de connexion : l'utilisateur a fermé la fenêtre de choix (rien à signaler) ou vraie erreur.
pub enum ConnectError {
    Cancelled,
    Failed(String),
}

/// Fenêtre de choix du navigateur puis connexion GATT (3 essais, comme niimbluelib) et abonnement aux
/// notifications. Renvoie le lien et le nom de l'appareil.
pub async fn connect_web(sinks: Sinks) -> Result<(Link, String), ConnectError> {
    let fail = |e: JsValue| ConnectError::Failed(js_error_text(&e));
    let bt: web_sys::Bluetooth = js_sys::Reflect::get(&window().navigator(), &"bluetooth".into()).map_err(fail)?.unchecked_into();
    let mut filters: Vec<web_sys::BluetoothLeScanFilterInit> = name_prefixes()
        .iter()
        .map(|p| {
            let f = web_sys::BluetoothLeScanFilterInit::new();
            f.set_name_prefix(p);
            f
        })
        .collect();
    let svc = web_sys::BluetoothLeScanFilterInit::new();
    svc.set_services(&[js_sys::JsString::from(NIIMBOT_SERVICE)]);
    filters.push(svc);
    let opts = web_sys::RequestDeviceOptions::new();
    opts.set_filters(&filters);
    opts.set_optional_services(&[js_sys::JsString::from(NIIMBOT_SERVICE)]);
    let device = match bt.request_device(&opts).await {
        Ok(d) => d,
        Err(e) if js_error_name(&e) == "NotFoundError" => return Err(ConnectError::Cancelled),
        Err(e) => return Err(fail(e)),
    };
    let gatt = device.gatt().ok_or_else(|| ConnectError::Failed("Device has no Bluetooth Generic Attribute Profile".into()))?;
    let mut attempt = 1;
    let ch = loop {
        match connect_gatt(&gatt).await {
            Ok(c) => break c,
            Err(e) if attempt < 3 && js_error_name(&e) == "NetworkError" => {
                gatt.disconnect();
                sleep(500).await;
                attempt += 1;
            }
            Err(e) => return Err(fail(e)),
        }
    };
    let Some(ch) = ch else {
        gatt.disconnect();
        return Err(ConnectError::Failed("Suitable device characteristic not found".into()));
    };
    let rx = sinks.rx.clone();
    let on_value = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
        let Some(c) = ev.target().map(|t| t.unchecked_into::<web_sys::BluetoothRemoteGattCharacteristic>()) else { return };
        if let Some(dv) = c.value() {
            let bytes = js_sys::Uint8Array::new_with_byte_offset_and_length(&dv.buffer(), dv.byte_offset() as u32, dv.byte_length() as u32).to_vec();
            let _ = rx.unbounded_send(bytes);
        }
    });
    ch.add_event_listener_with_callback("characteristicvaluechanged", on_value.as_ref().unchecked_ref()).map_err(fail)?;
    let lost = sinks.lost.clone();
    let on_lost = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| lost());
    device.add_event_listener_with_callback("gattserverdisconnected", on_lost.as_ref().unchecked_ref()).map_err(fail)?;
    ch.start_notifications().await.map_err(fail)?;
    let name = device.name().unwrap_or_default();
    Ok((Link::Web(WebLink { device, ch, _on_value: on_value, _on_lost: on_lost }), name))
}

/// Connexion GATT et recherche de la caractéristique « notify + write without response » (niimbluelib).
async fn connect_gatt(gatt: &web_sys::BluetoothRemoteGattServer) -> Result<Option<web_sys::BluetoothRemoteGattCharacteristic>, JsValue> {
    let server = gatt.connect().await?;
    let services = server.get_primary_services().await?;
    for s in services.iter() {
        let s: web_sys::BluetoothRemoteGattService = s.unchecked_into();
        if s.uuid().len() < 5 {
            continue;
        }
        let chars = s.get_characteristics().await?;
        for c in chars.iter() {
            let c: web_sys::BluetoothRemoteGattCharacteristic = c.unchecked_into();
            let p = c.properties();
            if p.notify() && p.write_without_response() {
                return Ok(Some(c));
            }
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------------------------------------------------------
// Plugin blec (appli installée)

/// Prépare le Bluetooth : permissions Android (« Appareils à proximité »), adaptateur allumé.
async fn prepare_bluetooth() -> Result<(), String> {
    let ok = invoke("plugin:blec|check_permissions", json!({ "askIfDenied": true })).await?;
    if ok != Value::Bool(true) {
        return Err(t("Autorisation Bluetooth refusée : autoriser « Appareils à proximité » pour kabel dans les réglages."));
    }
    let st = invoke("plugin:blec|get_adapter_state", json!({})).await.unwrap_or(Value::Null);
    if st == "Off" {
        return Err(t("Bluetooth désactivé : l'activer puis réessayer."));
    }
    Ok(())
}

thread_local! {
    static SCAN: RefCell<Option<Channel>> = const { RefCell::new(None) };
}

/// Recherche les imprimantes pendant `ms` millisecondes ; `on_update` reçoit la liste (dernière utilisée en tête,
/// puis signal décroissant) à chaque annonce. Renvoie la dernière liste.
pub async fn scan(ms: u32, on_update: impl Fn(Vec<FoundPrinter>) + 'static) -> Result<Vec<FoundPrinter>, String> {
    prepare_bluetooth().await?;
    let last: Rc<RefCell<Vec<FoundPrinter>>> = Rc::new(RefCell::new(Vec::new()));
    let l2 = last.clone();
    let chan = Channel::new(move |devices: Value| {
        let saved = ls_get(LAST_PRINTER_KEY);
        let mut list: Vec<FoundPrinter> = devices
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|d| {
                        let address = d.get("address")?.as_str()?.to_string();
                        let name = d.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                        let services: Vec<String> =
                            d.get("services").and_then(Value::as_array).map(|s| s.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                        is_niimbot_candidate(&name, &services).then(|| FoundPrinter {
                            name: if name.trim().is_empty() { address.clone() } else { name },
                            rssi: d.get("rssi").and_then(Value::as_i64).unwrap_or(-100) as i32,
                            address,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        sort_printers(&mut list, saved.as_deref());
        *l2.borrow_mut() = list.clone();
        on_update(list);
    })?;
    let arg = chan.arg();
    SCAN.with(|s| *s.borrow_mut() = Some(chan));
    let r = invoke("plugin:blec|scan", json!({ "timeout": ms, "onDevices": arg, "allowIbeacons": false })).await;
    if let Err(e) = r {
        SCAN.with(|s| s.borrow_mut().take());
        return Err(e);
    }
    // la commande rend la main au début de la recherche : on attend sa fin
    sleep(ms + 300).await;
    let _ = invoke("plugin:blec|stop_scan", json!({})).await;
    SCAN.with(|s| s.borrow_mut().take());
    let out = last.borrow().clone();
    Ok(out)
}

pub async fn cancel_scan() {
    let _ = invoke("plugin:blec|stop_scan", json!({})).await;
}

/// Connexion par le plugin : MTU 512 demandé sous Android (23 octets par défaut, trop peu pour une ligne
/// d'image), recherche de la caractéristique série (celle des Niimbot, sinon la première « notify + write
/// without response »), abonnement aux notifications.
pub async fn connect_native(target: &FoundPrinter, sinks: Sinks) -> Result<Link, String> {
    prepare_bluetooth().await?;
    let _ = invoke("plugin:blec|set_android_mtu", json!({ "mtu": 512 })).await;
    let lost = sinks.lost.clone();
    let lost_chan = Channel::new(move |_| lost())?;
    invoke("plugin:blec|connect", json!({ "address": target.address, "onDisconnect": lost_chan.arg(), "allowIbeacons": false })).await?;
    let address = target.address.clone();
    let found = async {
        let services = invoke("plugin:blec|list_services", json!({ "address": address })).await?;
        find_channel(&services).ok_or_else(|| t("Caractéristique Niimbot introuvable sur cet appareil (est-ce bien l'imprimante ?)."))
    }
    .await;
    let (service, characteristic) = match found {
        Ok(x) => x,
        Err(e) => {
            let _ = invoke("plugin:blec|disconnect", json!({ "address": address })).await;
            return Err(e);
        }
    };
    let rx = sinks.rx.clone();
    let data_chan = Channel::new(move |data: Value| {
        if let Some(a) = data.as_array() {
            let bytes: Vec<u8> = a.iter().filter_map(|x| x.as_u64().map(|b| b as u8)).collect();
            let _ = rx.unbounded_send(bytes);
        }
    })?;
    let sub = invoke(
        "plugin:blec|subscribe",
        json!({ "address": address, "characteristic": characteristic, "service": service, "onData": data_chan.arg() }),
    )
    .await;
    if let Err(e) = sub {
        let _ = invoke("plugin:blec|disconnect", json!({ "address": address })).await;
        return Err(e);
    }
    Ok(Link::Native(NativeLink { address, service, characteristic, _data: data_chan, _lost: lost_chan }))
}

/// Caractéristique série dans la liste des services renvoyée par le plugin.
pub fn find_channel(services: &Value) -> Option<(String, String)> {
    let mut fallback = None;
    for s in services.as_array()? {
        let su = s.get("uuid").and_then(Value::as_str).unwrap_or("");
        if su.len() < 5 {
            continue;
        }
        for c in s.get("characteristics").and_then(Value::as_array).into_iter().flatten() {
            let cu = c.get("uuid").and_then(Value::as_str).unwrap_or("");
            let props = c.get("properties").and_then(Value::as_u64).unwrap_or(0);
            if su.eq_ignore_ascii_case(NIIMBOT_SERVICE) && cu.eq_ignore_ascii_case(NIIMBOT_CHARACTERISTIC) {
                return Some((su.to_string(), cu.to_string()));
            }
            if fallback.is_none() && props & PROP_NOTIFY != 0 && props & PROP_WRITE_WITHOUT_RESPONSE != 0 {
                fallback = Some((su.to_string(), cu.to_string()));
            }
        }
    }
    fallback
}
