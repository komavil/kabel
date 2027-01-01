// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vue « À propos » (SPEC §6.6) : identité (version, auteurs, licence, code source), avertissement IA, mises à jour
//! (résumé et lien vers la section Mise à jour, `ui/maj.rs`),
//! langue et thème de l'interface (Auto / Clair / Sombre, app/theme.js), lien vers la vue Ports.

use super::common::icon;
use crate::i18n::{lang, t, tp};
use crate::platform::{invoke, is_tauri, local_date, ls_set};
use crate::state::{self, app, Route};
use crate::update::{self, VERSION};
use kabel_core::i18n::{Lang, LANG_KEY};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;

pub const LICENCE_URL: &str = "https://www.gnu.org/licenses/agpl-3.0.html";
pub const SITE_FR: &str = "https://komavil.eu/fr/kabel/";
pub const SITE_EN: &str = "https://komavil.eu/en/kabel/";
pub const SOURCE_URL: &str = "https://github.com/komavil/kabel";

/// Lien externe : nouvel onglet dans la PWA, navigateur du système dans l'appli installée (plugin opener).
fn lien(url: &'static str, texte: String) -> impl IntoView {
    view! {
        <a href=url target="_blank" rel="noopener noreferrer" on:click=move |e| {
            if is_tauri() {
                e.prevent_default();
                spawn_local(async move {
                    let _ = invoke("plugin:opener|open_url", json!({ "url": url })).await;
                });
            }
        }>{texte}</a>
    }
}

/// Clé localStorage de la préférence de thème, lue par app/theme.js avant le premier rendu.
pub const THEME_KEY: &str = "kabel.theme";

/// Préférence de thème courante : « auto » (suit le système), « clair » ou « sombre ».
fn theme_pref() -> String {
    match crate::platform::ls_get(THEME_KEY).as_deref() {
        Some("clair") => "clair".into(),
        Some("sombre") => "sombre".into(),
        _ => "auto".into(),
    }
}

/// Enregistre la préférence puis demande à app/theme.js de l'appliquer (événement « kabel-theme », sans rechargement).
fn set_theme(p: &str) {
    ls_set(THEME_KEY, p);
    if let Ok(ev) = web_sys::Event::new("kabel-theme") {
        let _ = crate::platform::window().dispatch_event(&ev);
    }
}

pub fn view() -> impl IntoView {
    let a = app();
    let theme = RwSignal::new(theme_pref());
    let choisir = move |p: &'static str| {
        set_theme(p);
        theme.set(p.to_string());
    };
    let maj = a.maj;
    let locale = lang().locale().to_string();
    let status = move || {
        maj.with(|m| {
            if let Some(e) = &m.error {
                view! { <span class="danger-text">{tp("Recherche de mise à jour impossible : {e}", &[("e", e.clone())])}</span> }.into_any()
            } else if let Some(v) = &m.available {
                view! { <b class="strong-title">{update::available_text(v)}</b> }.into_any()
            } else if m.last.is_some() {
                view! { <span class="st ok">{tp("kabel est à jour (version {v}).", &[("v", VERSION.to_string())])}</span> }.into_any()
            } else {
                view! { <span class="muted">{t("Pas encore recherché.")}</span> }.into_any()
            }
        })
    };
    let detail = move || {
        maj.with(|m| {
            let d = m.last.map(|l| local_date(&wasm_bindgen::JsValue::from_f64(l), &locale)).unwrap_or_else(|| "—".into());
            if m.auto != Some(true) {
                tp("Recherche automatique désactivée. Dernière recherche : {d}.", &[("d", d)])
            } else if m.mode.as_deref() == Some("web") {
                tp("Recherche automatique toutes les 24 h. Dernière recherche : {d}.", &[("d", d)])
            } else {
                tp("Recherche automatique toutes les 24 h sur GitHub (aucune donnée envoyée). Dernière recherche : {d}.", &[("d", d)])
            }
        })
    };
    let set_lang = |l: Lang| {
        if l != lang() {
            ls_set(LANG_KEY, l.code());
            let _ = crate::platform::window().location().reload();
        }
    };
    view! {
        <div class="page-head"><div><h1 id="h-ap">{t("À propos")}</h1></div></div>
        <div class="about-grid">
            <div>
                <div class="panel">
                    <div class="body stack g16">
                        <div class="ap-head">
                            <svg class="logo-sombre" aria-hidden="true" inner_html={"<use href=\"#i-logo\"></use>"}></svg>
                            <svg class="logo-clair" aria-hidden="true" inner_html={"<use href=\"#i-logo-clair\"></use>"}></svg>
                            <div>
                                <div class="ap-name">"kabel"<span class="ap-ver">{VERSION}</span></div>
                                <div class="muted fs13">{t("Étiquettes serveurs et câbles réseau pour Niimbot D110 : modèles, lots, impression Bluetooth, hors ligne.")}</div>
                            </div>
                        </div>
                        <div class="ap-slogan">
                            <em>{t("L'intelligence artificielle est formidable, ne lui faites pas confiance.")}</em>
                            <span>{t("kabel a été écrit avec l'aide d'une IA : malgré tous ses talents, elle se trompe parfois, exactement comme les humains. Vérifiez vos sauvegardes 😊")}</span>
                        </div>
                        <ul class="spec-list">
                            <li><span class="k">{t("Version")}</span><span class="v mono">{VERSION}</span></li>
                            <li><span class="k">{t("Auteurs")}</span><span class="v">{t("Gregory Roche et Claude Code")}</span></li>
                            <li><span class="k">{t("Licence")}</span><span class="v">{lien(LICENCE_URL, "AGPL-3.0-or-later".to_string())}</span></li>
                            <li><span class="k">{t("Site web")}</span><span class="v mono">{let u = if lang() == Lang::Fr { SITE_FR } else { SITE_EN }; lien(u, u.trim_start_matches("https://").to_string())}</span></li>
                            <li><span class="k">{t("Code source")}</span><span class="v mono">{lien(SOURCE_URL, "github.com/komavil/kabel".to_string())}</span></li>
                            <li><span class="k">{t("Confidentialité")}</span><span class="v w60">{t("Ce programme ne transmet aucune information à d'autres systèmes en réseau, sauf demande expresse de l'utilisateur ou de la personne qui l'installe ou l'utilise.")}</span></li>
                            <li><span class="k">{t("Marques")}</span><span class="v w60">{t("Les noms et logos cités (page Ports) sont des marques de leurs propriétaires respectifs ; logos Simple Icons, CC0.")}</span></li>
                            <li><span class="k">{t("Données")}</span><span class="v w60">{t("Tout reste sur cet appareil : modèles, historique et réglages ne sont envoyés nulle part.")}</span></li>
                        </ul>
                    </div>
                </div>
            </div>
            <div class="stack">
                <div class="panel">
                    <div class="head">{icon("refresh")}<h2>{t("Mises à jour")}</h2></div>
                    <div class="body stack g10">
                        <div>{status}</div>
                        <label class="check fs13"><span class="switch">
                            <input type="checkbox" prop:checked=move || maj.with(|m| m.auto == Some(true)) on:change=move |e| update::set_auto(event_target_checked(&e))/>
                            <span class="slider"></span></span>{t("Recherche automatique toutes les 24 h")}</label>
                        <div class="muted">{detail}</div>
                        <div class="form-actions">
                            <button class="btn btn-ghost" disabled=move || maj.with(|m| m.busy || m.install.is_some()) on:click=|_| update::check()>
                                {icon("refresh")}{move || if maj.with(|m| m.busy) { t("Recherche…") } else { t("Rechercher maintenant") }}
                            </button>
                            <button class=move || if maj.with(|m| m.available.is_some()) { "btn btn-primary" } else { "btn btn-ghost" } on:click=|_| state::go(Route::Update)>
                                {icon("download")}{t("Ouvrir la section Mise à jour")}
                            </button>
                        </div>
                    </div>
                </div>
                <div class="panel">
                    <div class="head">{icon("download")}<h2>{t("Sauvegarde de l'application")}</h2></div>
                    <div class="body stack g10">
                        <div class="muted">{t("Fichier .kbak chiffré avec tout l'état de kabel (modèles, historique, réglages, lot en cours), différent de l'export des modèles.")}</div>
                        <div class="form-actions">
                            <button class="btn btn-ghost" on:click=|_| state::go(Route::Backup)>{t("Ouvrir la sauvegarde")}</button>
                        </div>
                    </div>
                </div>
                <div class="panel">
                    <div class="head">{icon("globe")}<h2>{t("Ports et flux réseau")}</h2></div>
                    <div class="body stack g10">
                        <div class="muted">{t("Ports TCP / UDP, Bluetooth et schémas de déploiement : ce que kabel ouvre et contacte.")}</div>
                        <div class="form-actions">
                            <button class="btn btn-ghost" on:click=|_| state::go(Route::Ports)>{t("Voir les ports")}</button>
                        </div>
                    </div>
                </div>
                <div class="panel">
                    <div class="head">{icon("globe")}<h2>{t("Langue de l'interface")}</h2></div>
                    <div class="body">
                        <div class="lang-choice" role="group" aria-label=t("Langue de l'interface")>
                            <button aria-pressed=(lang() == Lang::Fr).to_string() lang="fr" on:click=move |_| set_lang(Lang::Fr)>"Français"<small>"Interface en français"</small></button>
                            <button aria-pressed=(lang() == Lang::En).to_string() lang="en" on:click=move |_| set_lang(Lang::En)>"English"<small>"English interface"</small></button>
                        </div>
                        <div class="muted mt10">{t("Changer de langue recharge l'interface.")}</div>
                    </div>
                </div>
                <div class="panel">
                    <div class="head">{icon("globe")}<h2>{t("Thème de l'interface")}</h2></div>
                    <div class="body">
                        <div class="lang-choice theme-choice" role="group" aria-label=t("Thème de l'interface")>
                            <button aria-pressed=move || (theme.get() == "auto").to_string() on:click=move |_| choisir("auto")>{t("Auto")}<small>{t("Suit le thème du système")}</small></button>
                            <button aria-pressed=move || (theme.get() == "clair").to_string() on:click=move |_| choisir("clair")>{t("Clair")}<small>{t("Fond clair")}</small></button>
                            <button aria-pressed=move || (theme.get() == "sombre").to_string() on:click=move |_| choisir("sombre")>{t("Sombre")}<small>{t("Fond sombre")}</small></button>
                        </div>
                        <div class="muted mt10">{t("Mémorisé sur cet appareil. L'étiquette reste noir sur blanc, comme imprimée.")}</div>
                    </div>
                </div>
            </div>
        </div>
    }
}
