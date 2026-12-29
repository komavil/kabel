// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vue « Ports » (#/ports, ouverte depuis À propos) : section Ports commune à toutes les applis (v2) — onglets par
//! façon de déployer, schéma de topologie sobre (le schéma porte les ports), légende, tableau 3 colonnes
//! Source → Destination | Port | Protocole et bouton Copier. Même rendu (mêmes éléments et classes) que le composant
//! commun ports-view.js, écrit en Leptos.
//! Données : `ports_data.json` généré par tools/docs/schema-ports.py (même source que docs/ports.md), SVG sans
//! <style> ; styles dans app/ports.css (feuille séparée générée, CSP style-src 'self').

use crate::i18n::{lang, t};
use crate::state::{self, Route};
use kabel_core::i18n::Lang;
use leptos::prelude::*;
use serde::Deserialize;

static PORTS_JSON: &str = include_str!("../ports_data.json");

#[derive(Deserialize, Clone)]
pub struct Txt {
    pub titre: String,
    pub flux: String,
    pub port: String,
    pub proto: String,
    pub option: String,
    pub tableau: String,
    pub copier: String,
    pub copie: String,
    pub leg_tcp: String,
    pub leg_udp: String,
    pub leg_autre: String,
    pub leg_sens: String,
    pub leg_opt: String,
    pub marques: String,
}

#[derive(Deserialize, Clone)]
pub struct Schema {
    pub id: String,
    pub titre: String,
    pub desc: String,
    pub svg: String,
}

#[derive(Deserialize, Clone)]
pub struct Ligne {
    pub de: String,
    pub vers: String,
    pub port: String,
    pub proto: String,
    pub opt: bool,
    pub note: String,
}

#[derive(Deserialize, Clone)]
pub struct Contenu {
    pub txt: Txt,
    pub intro: String,
    pub schemas: Vec<Schema>,
    pub lignes: Vec<Ligne>,
    pub copie: String,
    pub notes: Vec<String>,
}

#[derive(Deserialize)]
struct Tout {
    fr: Contenu,
    en: Contenu,
}

/// Contenu de la page dans une langue.
pub fn contenu(l: Lang) -> Contenu {
    let tout: Tout = serde_json::from_str(PORTS_JSON).expect("ports_data.json valide");
    if l == Lang::Fr {
        tout.fr
    } else {
        tout.en
    }
}

/// Thème courant de l'interface : `data-theme` posé sur <html> par app/theme.js ("light" ou "dark").
fn theme_html() -> String {
    crate::platform::window()
        .document()
        .and_then(|d| d.document_element())
        .and_then(|e| e.get_attribute("data-theme"))
        .unwrap_or_else(|| "dark".into())
}

/// Suit les changements de thème (À propos › Thème, ou système en mode Auto) : observe l'attribut `data-theme`.
fn suivre_theme(sig: RwSignal<String>) {
    use wasm_bindgen::prelude::*;
    let Some(html) = crate::platform::window().document().and_then(|d| d.document_element()) else { return };
    let cb = Closure::<dyn FnMut()>::new(move || sig.set(theme_html()));
    if let Ok(obs) = web_sys::MutationObserver::new(cb.as_ref().unchecked_ref()) {
        let init = web_sys::MutationObserverInit::new();
        init.set_attributes(true);
        init.set_attribute_filter(&js_sys::Array::of1(&JsValue::from_str("data-theme")));
        let _ = obs.observe_with_options(&html, &init);
    }
    cb.forget(); // la vue reste montée toute la vie de la page
}

/// Copie dans le presse-papiers ; repli execCommand quand l'API asynchrone n'est pas disponible.
fn copier(texte: String, fait: impl Fn() + 'static) {
    let w = crate::platform::window();
    if w.is_secure_context() {
        let p = w.navigator().clipboard().write_text(&texte);
        wasm_bindgen_futures::spawn_local(async move {
            if wasm_bindgen_futures::JsFuture::from(p).await.is_ok() {
                fait();
            }
        });
        return;
    }
    use wasm_bindgen::JsCast;
    let Some(doc) = w.document() else { return };
    let Ok(ta) = doc.create_element("textarea") else { return };
    let ta: web_sys::HtmlTextAreaElement = ta.unchecked_into();
    ta.set_value(&texte);
    let _ = ta.set_attribute("readonly", "");
    let _ = ta.class_list().add_1("psv-tampon");
    if let Some(b) = doc.body() {
        let _ = b.append_child(&ta);
        ta.select();
        let ok = doc.unchecked_ref::<web_sys::HtmlDocument>().exec_command("copy").unwrap_or(false);
        let _ = b.remove_child(&ta);
        if ok {
            fait();
        }
    }
}

pub fn view() -> impl IntoView {
    let c = contenu(lang());
    let tx = c.txt.clone();
    let theme = RwSignal::new(theme_html());
    suivre_theme(theme);
    let onglet = RwSignal::new(0usize);
    let copie = RwSignal::new(false);
    let schemas = c.schemas.clone();
    let n = schemas.len();

    let onglets = (n > 1).then(|| {
        let boutons = schemas
            .iter()
            .enumerate()
            .map(|(i, s)| {
                view! {
                    <button type="button" class="psv-tab" role="tab" aria-selected=move || (onglet.get() == i).to_string()
                        on:click=move |_| onglet.set(i)>{s.titre.clone()}</button>
                }
            })
            .collect_view();
        view! { <div class="psv-tabs" role="tablist">{boutons}</div> }
    });
    let s_desc = schemas.clone();
    let s_vide = schemas.clone();
    let s_svg = schemas.clone();
    let s_titre = schemas.clone();
    let lignes = c
        .lignes
        .iter()
        .map(|r| {
            let opt = r.opt.then(|| view! { <span class="psv-opt">{tx.option.clone()}</span> });
            let note = (!r.note.is_empty()).then(|| view! { <span class="psv-note">{r.note.clone()}</span> });
            view! {
                <tr>
                    <td>{r.de.clone()}<span class="psv-ar">"→"</span>{r.vers.clone()}{opt}{note}</td>
                    <td class="psv-n">{r.port.clone()}</td>
                    <td>{r.proto.clone()}</td>
                </tr>
            }
        })
        .collect_view();
    let notes = (!c.notes.is_empty()).then(|| {
        let li = c.notes.iter().map(|x| view! { <li>{x.clone()}</li> }).collect_view();
        view! { <ul class="psv-notes">{li}</ul> }
    });
    let leg_opt = tx.leg_opt.split_once(':').map(|(_, b)| b.trim().to_string()).unwrap_or(tx.leg_opt.clone());
    let texte_copie = c.copie.clone();
    let (lib_copier, lib_copie) = (tx.copier.clone(), tx.copie.clone());
    let clic_copier = move |_| {
        copier(texte_copie.clone(), move || {
            copie.set(true);
            set_timeout(move || copie.set(false), std::time::Duration::from_millis(1500));
        })
    };

    view! {
        <div class="page-head">
            <div><h1 id="h-ports">{tx.titre.clone()}</h1></div>
            <button class="btn btn-ghost" on:click=|_| state::go(Route::About)>{t("À propos")}</button>
        </div>
        <div class="panel"><div class="body">
            <div class=move || format!("psv psv-{}", theme.get())>
                {(!c.intro.is_empty()).then(|| view! { <p class="psv-intro">{c.intro.clone()}</p> })}
                {onglets}
                <p class="psv-desc" class:psv-cache=move || s_vide[onglet.get()].desc.is_empty()>
                    {move || s_desc[onglet.get()].desc.clone()}
                </p>
                <div class="psv-canvas" aria-label=move || s_titre[onglet.get()].titre.clone()
                    inner_html=move || s_svg[onglet.get()].svg.clone()></div>
                <div class="psv-leg">
                    <span><i></i>{tx.leg_tcp.clone()}</span>
                    <span><i class="u"></i>{tx.leg_udp.clone()}</span>
                    <span><i class="a"></i>{tx.leg_autre.clone()}</span>
                    <span>{format!("→ {}", tx.leg_sens)}</span>
                    <span><b>"443/TCP"</b>{leg_opt}</span>
                </div>
                <div class="psv-head">
                    <h3>{tx.tableau.clone()}</h3>
                    <button type="button" class="psv-copy" on:click=clic_copier>
                        {move || if copie.get() { lib_copie.clone() } else { lib_copier.clone() }}
                    </button>
                </div>
                <div class="psv-tw"><table>
                    <thead><tr><th>{tx.flux.clone()}</th><th class="psv-c">{tx.port.clone()}</th><th class="psv-c">{tx.proto.clone()}</th></tr></thead>
                    <tbody>{lignes}</tbody>
                </table></div>
                {notes}
                <p class="psv-marques">{tx.marques.clone()}</p>
            </div>
        </div></div>
    }
}
