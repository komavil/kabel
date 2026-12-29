// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vue « Mise à jour » (`#/maj`, ouverte depuis À propos et le bandeau « version disponible ») : version
//! installée, façon dont kabel est installé, dernière version publiée (date), dernière recherche, recherche
//! automatique (accord de l'utilisateur), « Rechercher maintenant », « Télécharger et installer » avec avancement
//! (téléchargement, vérification SHA-256, installation), notes de version. Logique : `crate::update`.

use super::common::{icon, icon_cls};
use crate::i18n::{lang, t, tp};
use crate::platform::local_date;
use crate::state::{self, app, Route};
use crate::update::{self, Action, VERSION};
use kabel_core::maj::{blocs, plus_recente, Bloc, Mode};
use leptos::prelude::*;

const RELEASES: &str = "https://github.com/komavil/kabel/releases";

/// Notes de version : titres, puces et paragraphes, toujours en texte (jamais interprétées en HTML).
fn notes_view(text: String) -> impl IntoView {
    let mut out: Vec<AnyView> = vec![];
    let mut puces: Vec<String> = vec![];
    let flush = |puces: &mut Vec<String>, out: &mut Vec<AnyView>| {
        if !puces.is_empty() {
            let items = std::mem::take(puces).into_iter().map(|p| view! { <li>{p}</li> }).collect_view();
            out.push(view! { <ul>{items}</ul> }.into_any());
        }
    };
    for b in blocs(&text) {
        match b {
            Bloc::Puce(p) => puces.push(p),
            Bloc::Titre(h) => {
                flush(&mut puces, &mut out);
                out.push(view! { <h3>{h}</h3> }.into_any());
            }
            Bloc::Texte(p) => {
                flush(&mut puces, &mut out);
                out.push(view! { <p>{p}</p> }.into_any());
            }
        }
    }
    flush(&mut puces, &mut out);
    out
}

/// Date `AAAA-MM-JJ` au format de la langue de l'interface.
fn local_day(iso: &str) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_str(&format!("{iso}T12:00:00Z")));
    if d.get_time().is_nan() {
        return iso.to_string();
    }
    let opts = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&opts, &"dateStyle".into(), &"medium".into());
    d.to_locale_date_string(lang().locale(), &opts).as_string().unwrap_or_else(|| iso.to_string())
}

/// Explication du bouton principal selon le mode.
fn how(mode: Mode) -> String {
    match mode {
        Mode::Installee => t("L'installateur est téléchargé, sa signature et son empreinte SHA-256 (SHA256SUMS de la même version) sont vérifiées, puis il s'installe sans fenêtre. Modèles, historique et réglages sont gardés."),
        Mode::Android => t("L'APK est téléchargé et son empreinte SHA-256 comparée à SHA256SUMS de la même version, puis l'installateur d'Android s'ouvre : confirmez l'installation. Modèles, historique et réglages sont gardés."),
        Mode::Portable => t("Version portable : téléchargez le zip sur la page de la version et dépliez-le par-dessus le dossier kabel ; le dossier kabel-data (modèles, historique, réglages) est gardé."),
        Mode::Web => t("Application web : le serveur fournit la nouvelle version, préparée hors ligne par le navigateur ; « Recharger » l'affiche. Modèles, historique et réglages sont gardés."),
    }
}

pub fn view() -> impl IntoView {
    let a = app();
    let maj = a.maj;
    let locale = lang().locale().to_string();
    let mode = Memo::new(move |_| maj.with(update::current_mode));
    let busy = move || maj.with(|m| m.busy || m.install.is_some());

    let latest = move || {
        maj.with(|m| match (&m.release, update::current_mode(m)) {
            (_, Mode::Web) => match &m.available {
                Some(_) => t("nouvelle version prête (« Recharger »)"),
                None => t("fournie par le serveur de l'application web"),
            },
            (Some(r), _) if r.published.is_empty() => r.version.clone(),
            (Some(r), _) => tp("{v} (publiée le {d})", &[("v", r.version.clone()), ("d", local_day(&r.published))]),
            (None, _) => t("inconnue : « Rechercher maintenant »"),
        })
    };
    let last = {
        let locale = locale.clone();
        move || maj.with(|m| m.last.map(|l| local_date(&wasm_bindgen::JsValue::from_f64(l), &locale)).unwrap_or_else(|| t("jamais")))
    };
    let status = move || {
        maj.with(|m| {
            if let Some(e) = &m.error {
                view! { <span class="danger-text">{icon("alert")}{tp("Échec : {e}", &[("e", e.clone())])}</span> }.into_any()
            } else if let Some(i) = &m.info {
                view! { <span class="ok-text">{i.clone()}</span> }.into_any()
            } else if m.busy {
                view! { <span class="muted">{icon_cls("spinner", "spin")}{t("Recherche…")}</span> }.into_any()
            } else if let Some(v) = &m.available {
                view! { <b class="maj-warn">{update::available_text(v)}</b> }.into_any()
            } else if m.last.is_some() {
                view! { <span class="st ok">{tp("kabel {v} est à jour.", &[("v", VERSION.to_string())])}</span> }.into_any()
            } else {
                view! { <span class="muted">{t("Pas encore recherché.")}</span> }.into_any()
            }
        })
    };
    let newer = move || maj.with(|m| m.available.is_some() || m.release.as_ref().is_some_and(|r| plus_recente(&r.version, VERSION)));
    let file = move || {
        maj.with(|m| {
            let mode = update::current_mode(m);
            let r = m.release.as_ref()?;
            let f = r.asset_for(mode)?;
            let sums = r.sums_for(mode).map(|s| s.name.clone()).unwrap_or_else(|| "SHA256SUMS".into());
            Some(tp("Fichier : {f} ({s} Mo) ; empreinte SHA-256 comparée à {sums} avant installation.", &[
                ("f", f.name.clone()),
                ("s", crate::i18n::num((f.size as f64 / 1e5).round() / 10.0)),
                ("sums", sums),
            ]))
        })
    };
    let missing = move || {
        maj.with(|m| {
            let mode = update::current_mode(m);
            let r = m.release.as_ref()?;
            (matches!(mode, Mode::Installee | Mode::Android) && plus_recente(&r.version, VERSION) && update::action(m) == Action::Page)
                .then(|| t("Le fichier de cette version ou son SHA256SUMS manque dans la release : installation automatique impossible, ouvrez la page de la version."))
        })
    };
    let progress = move || {
        maj.with(|m| {
            let p = m.install?;
            Some(view! {
                <div class="maj-progress">
                    {if p >= 0 {
                        view! { <progress max="100" value=p.to_string() aria-labelledby="maj-etape"></progress> }.into_any()
                    } else {
                        view! { <progress aria-labelledby="maj-etape"></progress> }.into_any()
                    }}
                    <span class="muted fs13" id="maj-etape">{update::button_label(m)}</span>
                    <span class="sr-only" role="status">{update::step_label(m)}</span>
                </div>
            })
        })
    };
    let page = move || maj.with(|m| m.release.as_ref().map(|r| r.page.clone()));
    let notes = move || maj.with(|m| m.release.as_ref().map(|r| (r.version.clone(), r.notes.clone())));

    view! {
        <div class="page-head">
            <div><h1 id="h-maj">{t("Mise à jour")}</h1>
                <div class="sub">{t("Version installée, dernière version publiée, notes de version et installation au clic.")}</div></div>
            <div class="actions"><button class="btn btn-ghost" on:click=|_| state::go(Route::About)>{icon("right")}{t("Retour à À propos")}</button></div>
        </div>
        <div class="about-grid">
            <div class="stack">
                <div class="panel">
                    <div class="head">{icon("refresh")}<h2>{t("Version")}</h2></div>
                    <div class="body stack g16">
                        <ul class="spec-list">
                            <li><span class="k">{t("Version installée")}</span><span class="v mono">{VERSION}</span></li>
                            <li><span class="k">{t("Installation")}</span><span class="v">{move || t(mode.get().label_fr())}</span></li>
                            <li><span class="k">{t("Dernière version")}</span><span class=move || if maj.with(|m| m.release.is_some() && update::current_mode(m) != Mode::Web) { "v mono" } else { "v" }>{latest}</span></li>
                            <li><span class="k">{t("Dernière recherche")}</span><span class="v">{last}</span></li>
                        </ul>
                        <div role="status" aria-live="polite">{status}</div>
                        {progress}
                        <div class="form-actions">
                            <button class="btn btn-ghost" aria-disabled=move || busy().to_string() on:click=move |_| if !busy() { update::check() }>
                                {icon("refresh")}{move || if maj.with(|m| m.busy) { t("Recherche…") } else { t("Rechercher maintenant") }}
                            </button>
                            {move || newer().then(|| view! {
                                <button class="btn btn-primary" aria-disabled=move || busy().to_string() on:click=move |_| if !busy() { update::install() }>
                                    {icon("download")}{move || maj.with(update::button_label)}
                                </button>
                            })}
                        </div>
                        {move || newer().then(|| view! {
                            <div class="stack g10">
                                <div class="muted">{move || how(mode.get())}</div>
                                {move || (mode.get() == Mode::Installee).then(|| view! { <div class="maj-warn">{t("kabel se ferme pendant l'installation puis redémarre dans la nouvelle version.")}</div> })}
                                {move || file().map(|f| view! { <div class="muted fs13">{f}</div> })}
                                {move || missing().map(|f| view! { <div class="warn-text maj-warn fs13">{icon("alert")}{f}</div> })}
                            </div>
                        })}
                        {move || page().map(|u| view! {
                            <div><a href=u.clone() target="_blank" rel="noopener noreferrer" on:click=move |e| {
                                if crate::platform::is_tauri() {
                                    e.prevent_default();
                                    update::open_url(u.clone());
                                }
                            }>{t("Page de la version sur GitHub")}<span class="sr-only">{t(" (nouvel onglet)")}</span></a></div>
                        })}
                    </div>
                </div>
                <div class="panel">
                    <div class="head">{icon("globe")}<h2>{t("Recherche automatique")}</h2></div>
                    <div class="body stack g10">
                        <label class="check fs13"><span class="switch">
                            <input type="checkbox" prop:checked=move || maj.with(|m| m.auto == Some(true)) on:change=move |e| update::set_auto(event_target_checked(&e))/>
                            <span class="slider"></span></span>{t("Rechercher automatiquement au démarrage puis toutes les 24 h")}</label>
                        <div class="muted fs13">{move || if mode.get() == Mode::Web {
                            t("Sans cet interrupteur, kabel ne cherche une nouvelle version que sur « Rechercher maintenant ». La version web interroge seulement son propre serveur.")
                        } else {
                            t("Sans cet interrupteur, kabel ne contacte GitHub que sur « Rechercher maintenant ». Seuls api.github.com (recherche), github.com et l'hôte des fichiers de GitHub (téléchargement) sont contactés ; aucune donnée n'est envoyée.")
                        }}</div>
                    </div>
                </div>
            </div>
            <div class="stack">
                <div class="panel">
                    <div class="head">{icon("info")}<h2>{t("Notes de version")}</h2></div>
                    <div class="body">
                        {move || match notes() {
                            Some((v, n)) if !n.trim().is_empty() => view! {
                                <div class="maj-notes" tabindex="0" role="region" aria-label=tp("Notes de version de kabel {v}", &[("v", v)])>{notes_view(n)}</div>
                            }.into_any(),
                            Some(_) => view! { <div class="muted">{t("Pas de notes pour cette version : voir la page de la version.")}</div> }.into_any(),
                            None if mode.get() == Mode::Web => view! {
                                <div class="muted">{t("Les notes de chaque version sont publiées sur la page des versions de kabel sur GitHub.")}</div>
                                <div class="mt10"><a href=RELEASES target="_blank" rel="noopener noreferrer">{t("Versions de kabel sur GitHub")}<span class="sr-only">{t(" (nouvel onglet)")}</span></a></div>
                            }.into_any(),
                            None => view! { <div class="muted">{t("« Rechercher maintenant » affiche ici les notes de la dernière version.")}</div> }.into_any(),
                        }}
                    </div>
                </div>
            </div>
        </div>
    }
}
