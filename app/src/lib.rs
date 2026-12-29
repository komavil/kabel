// SPDX-License-Identifier: AGPL-3.0-or-later
//! kabel 2.0 — interface Rust (Leptos, rendu côté client en WebAssembly).
//!
//! Même code pour la PWA (Web Bluetooth) et l'application installée Tauri 2 Windows / Android (plugin Bluetooth
//! `blec`, mises à jour signées). Tout le métier (rendu 1 bit, codes, séries, modèles, protocole Niimbot D110) est
//! dans `kabel-core` ; ce crate fait l'interface, le stockage (IndexedDB de kabel 1.x) et le transport.

pub mod i18n;
pub mod model;

#[cfg(target_arch = "wasm32")]
pub mod backup;
#[cfg(target_arch = "wasm32")]
pub mod ble;
#[cfg(target_arch = "wasm32")]
pub mod canvas;
#[cfg(target_arch = "wasm32")]
pub mod idb;
#[cfg(target_arch = "wasm32")]
pub mod platform;
#[cfg(target_arch = "wasm32")]
pub mod printer;
#[cfg(target_arch = "wasm32")]
pub mod state;
#[cfg(target_arch = "wasm32")]
pub mod ui;
#[cfg(target_arch = "wasm32")]
pub mod update;

#[cfg(target_arch = "wasm32")]
mod boot {
    use crate::i18n::{set_lang, t};
    use crate::platform::{document, is_tauri, ls_get, window};
    use crate::state::{app, Link, Route};
    use kabel_core::i18n::{Lang, LANG_KEY};
    use leptos::prelude::*;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    /// Point d'entrée appelé par le module JavaScript généré (wasm-bindgen).
    #[wasm_bindgen(start)]
    pub fn start() {
        let nav = window().navigator().language().unwrap_or_default();
        let l = Lang::detect(ls_get(LANG_KEY).as_deref(), &nav);
        set_lang(l);
        let doc = document();
        if let Some(html) = doc.document_element() {
            let _ = html.set_attribute("lang", l.code());
        }
        doc.set_title(&format!("kabel — {}", t("Étiquettes serveurs et câbles")));
        if let Ok(Some(m)) = doc.query_selector("meta[name=\"description\"]") {
            let _ = m.set_attribute("content", &t("Étiquettes serveurs et câbles réseau pour Niimbot D110 — impression Bluetooth, hors ligne."));
        }

        let a = app();
        // mise en page téléphone (< 720 px)
        if let Ok(Some(mq)) = window().match_media("(max-width: 719px)") {
            a.mobile.set(mq.matches());
            let mq2 = mq.clone();
            let cb = Closure::<dyn FnMut()>::new(move || a.mobile.set(mq2.matches()));
            let _ = mq.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
            cb.forget();
        }
        // routage par le hash (#/etiquette, #/lot…)
        let route_now = || Route::from_hash(&window().location().hash().unwrap_or_default());
        a.route.set(route_now());
        let cb = Closure::<dyn FnMut()>::new(move || {
            let r = route_now();
            if r != a.route.get_untracked() {
                a.route.set(r);
                window().scroll_to_with_x_and_y(0.0, 0.0);
            }
        });
        let _ = window().add_event_listener_with_callback("hashchange", cb.as_ref().unchecked_ref());
        cb.forget();
        // imprimante : Web Bluetooth absent dans la PWA hors Chrome / Edge
        if !crate::printer::bluetooth_available() {
            a.printer.update(|p| p.link = Link::NoBluetooth);
        }
        // Échap ferme la fenêtre imprimante
        let _ = window_event_listener(leptos::ev::keydown, move |e| {
            if e.key() == "Escape" {
                a.printer_pop.set(false);
            }
        });

        if let Some(boot) = doc.get_element_by_id("boot") {
            boot.remove();
        }
        leptos::mount::mount_to_body(crate::ui::App);
        leptos::task::spawn_local(async {
            crate::state::load().await;
            crate::update::start();
            crate::backup::start_schedule();
        });
        let _ = is_tauri();
    }
}
