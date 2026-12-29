// SPDX-License-Identifier: AGPL-3.0-or-later
//! Coquille (SPEC §5) : barre du haut et imprimante, onglets haut / bas, bandeaux, fenêtre « Imprimante »,
//! dialogue « Choisir l'imprimante », dialogues de confirmation, toasts.

use super::common::{icon, icon_cls};
use crate::i18n::{t, tp};
use crate::model::{signal_bars, FoundPrinter};
use crate::state::{self, app, Confirm, Link, Route, ToastKind};
use crate::{ble, printer, update};
use kabel_core::niimbot::models::PRINT_TASK_NAMES;
use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

/// Barre du haut (48 px) : logo, nom, état de l'imprimante.
pub fn topbar() -> impl IntoView {
    let a = app();
    let p = a.printer;
    let printing = move || a.progress.with(|x| x.as_ref().map(|x| (x.done, x.total)));
    let battery_low = move || p.with(|p| p.battery.is_some_and(|b| b <= 20));
    let connected_view = move || {
        let pr = p.get();
        let model = pr.label();
        let bat = pr.battery.map(|b| format!("{b} %"));
        let aria = tp("Imprimante {m} connectée, ouvrir les réglages", &[("m", model.clone())]);
        view! {
            <button class="tb-printer" aria-haspopup="dialog" aria-label=aria on:click=move |_| a.printer_pop.update(|v| *v = !*v)>
                <span class="dot" class:on=move || printing().is_none() class:busy=move || printing().is_some() aria-hidden="true"></span>
                {icon("printer")}
                <span class="model-name">{model.clone()}</span>
                {move || match printing() {
                    Some((d, tot)) => view! { <span class="meta">{tp("· impression {d}/{t}", &[("d", d.to_string()), ("t", tot.to_string())])}</span> }.into_any(),
                    None => bat.clone().map(|b| view! { <span class="meta" class:low=battery_low><span class="model-name">"· "</span>{b}</span> }.into_any()).unwrap_or_else(|| ().into_any()),
                }}
                {icon_cls("down", "caret")}
            </button>
        }
    };
    view! {
        <header class="topbar">
            <a class="brand" href="#/etiquette" aria-label=t("kabel — accueil")>
                <svg aria-hidden="true" inner_html={"<use href=\"#i-logo\"></use>"}></svg>
                <span class="product">"kabel"</span>
                <span class="sep desk-only"></span>
                <span class="context desk-only">{t("Étiquettes serveurs et câbles")}</span>
            </a>
            <div class="topbar-spacer"></div>
            {move || match p.with(|p| p.link) {
                Link::Connected => connected_view().into_any(),
                Link::Connecting => view! {
                    <span class="tb-printer" role="status"><span class="dot busy" aria-hidden="true"></span><span class="model-name">{t("Connexion…")}</span></span>
                    <button class="btn btn-primary btn-connect" disabled aria-label=t("Connecter l'imprimante")>
                        {icon_cls("spinner", "spin")}<span class="lbl">{t("Connecter")}</span>
                    </button>
                }.into_any(),
                Link::Disconnected => view! {
                    <span class="tb-printer" role="status"><span class="dot" aria-hidden="true"></span><span class="model-name">{t("Imprimante non connectée")}</span></span>
                    <button class="btn btn-primary btn-connect" aria-label=t("Connecter l'imprimante") on:click=move |_| printer::connect_clicked()>
                        {icon("bt")}<span class="lbl">{t("Connecter")}</span>
                    </button>
                }.into_any(),
                Link::NoBluetooth => view! {
                    <span class="tb-printer" role="status"><span class="dot off" aria-hidden="true"></span><span class="model-name">{t("Bluetooth indisponible")}</span></span>
                    <button class="btn btn-primary btn-connect" disabled aria-label=t("Connecter l'imprimante (indisponible)")>
                        {icon("bt")}<span class="lbl">{t("Connecter")}</span>
                    </button>
                }.into_any(),
            }}
        </header>
    }
}

fn batch_count() -> Signal<usize> {
    let a = app();
    Signal::derive(move || a.batch.with(|b| b.rows.len()))
}

struct Tab {
    route: Route,
    icon: &'static str,
    label: &'static str,
}

const TABS: [Tab; 5] = [
    Tab { route: Route::Label, icon: "label", label: "Étiquette" },
    Tab { route: Route::Batch, icon: "batch", label: "Lot" },
    Tab { route: Route::Templates, icon: "tpl", label: "Modèles" },
    Tab { route: Route::History, icon: "hist", label: "Historique" },
    Tab { route: Route::About, icon: "info", label: "À propos" },
];

fn is_active(tab: Route, cur: Route) -> bool {
    tab == cur || (tab == Route::Templates && cur == Route::Editor) || (tab == Route::About && matches!(cur, Route::Ports | Route::Backup | Route::Update))
}

/// Onglets du haut (bureau, tablette).
pub fn navtabs() -> impl IntoView {
    let a = app();
    let n = batch_count();
    let links = TABS
        .iter()
        .map(|tab| {
            let r = tab.route;
            let active = move || is_active(r, a.route.get());
            let count = (r == Route::Batch).then_some({
                move || {
                    (n.get() > 0).then(|| view! { <span class="count" aria-label=tp("{n} étiquettes dans le lot", &[("n", n.get().to_string())])>{n.get()}</span> })
                }
            });
            view! {
                {(r == Route::About).then(|| view! { <span class="spacer"></span> })}
                <a href=r.hash() class:active=active aria-current=move || active().then_some("page")>
                    {icon_cls(tab.icon, "ico-sm")}{t(tab.label)}{count}
                </a>
            }
        })
        .collect_view();
    view! { <nav class="navtabs" aria-label=t("Navigation principale")>{links}</nav> }
}

/// Onglets du bas (téléphone).
pub fn bottom_nav() -> impl IntoView {
    let a = app();
    let n = batch_count();
    let links = TABS
        .iter()
        .map(|tab| {
            let r = tab.route;
            let active = move || is_active(r, a.route.get());
            let count = (r == Route::Batch).then_some(move || (n.get() > 0).then(|| view! { <span class="count">{n.get()}</span> }));
            view! {
                <a href=r.hash() class:active=active aria-current=move || active().then_some("page")>
                    {icon(tab.icon)}{t(tab.label)}{count}
                </a>
            }
        })
        .collect_view();
    view! { <nav class="bnav" aria-label=t("Navigation principale")>{links}</nav> }
}

/// Bandeaux : mise à jour disponible, Web Bluetooth absent, stockage indisponible.
pub fn banners() -> impl IntoView {
    let a = app();
    let maj = a.maj;
    let shown = move || {
        maj.with(|m| {
            let v = m.available.clone()?;
            let hidden = a.maj_hidden.get() == Some(v.clone()) && m.install.is_none();
            (!hidden).then_some(v)
        })
    };
    view! {
        {move || shown().map(|v| view! {
            <div class="banner" role="status">
                {icon("download")}
                <span class="txt">{update::available_text(&v)}</span>
                <button class="btn btn-primary btn-sm" on:click=|_| state::go(Route::Update)>
                    {t("Voir la mise à jour")}
                </button>
                <button class="icon-btn bare" aria-label=t("Masquer") title=t("Masquer") on:click=move |_| a.maj_hidden.set(Some(v.clone()))>{icon("x")}</button>
            </div>
        })}
        {move || (a.printer.with(|p| p.link) == Link::NoBluetooth).then(|| view! {
            <div class="banner warn" role="status">
                {icon("alert")}
                <span class="txt">{t("Web Bluetooth absent : utiliser Chrome ou Edge (Windows, Android), en HTTPS. Aperçu et PNG restent disponibles.")}</span>
            </div>
        })}
        {move || a.fatal.get().map(|e| view! {
            <div class="banner err" role="status">{icon("alert")}<span class="txt">{e}</span></div>
        })}
    }
}

/// Fenêtre « Imprimante » (ancrée sous la barre du haut ; feuille en bas sur téléphone).
pub fn printer_pop() -> impl IntoView {
    let a = app();
    let close = move || a.printer_pop.set(false);
    // fermeture si l'imprimante se déconnecte
    Effect::new(move |_| {
        if !a.printer.with(|p| p.connected()) {
            a.printer_pop.set(false);
        }
    });
    move || {
        a.printer_pop.get().then(|| {
            let p = a.printer.get();
            let task_forced = a.settings.with(|s| s.task.clone());
            let model = p.model.clone().unwrap_or_else(|| "—".into());
            let (task_txt, task_note) = if task_forced.is_empty() {
                (p.task.clone().unwrap_or_else(|| "D110".into()), t("(détectée)"))
            } else {
                (task_forced.clone(), t("(forcée)"))
            };
            let bat = p.battery;
            let low = bat.is_some_and(|b| b <= 20);
            let densities = (p.density_min..=p.density_max)
                .map(|d| {
                    let pressed = move || (state::density_tracked() == d).to_string();
                    view! {
                        <button type="button" aria-pressed=pressed on:click=move |_| {
                            a.settings.update(|s| s.density = Some(f64::from(d)));
                            state::save_settings();
                        }>{d.to_string()}</button>
                    }
                })
                .collect_view();
            let aide = tp(
                "{min} à {max} pour la {modele}, défaut {d}.",
                &[("min", p.density_min.to_string()), ("max", p.density_max.to_string()), ("modele", p.label()), ("d", p.density_default.to_string())],
            );
            let options = PRINT_TASK_NAMES
                .iter()
                .map(|n| {
                    let supported = *n == "D110";
                    let sel = task_forced == *n;
                    let lbl = if supported { n.to_string() } else { tp("{t} (non prise en charge)", &[("t", n.to_string())]) };
                    view! { <option value=*n selected=sel disabled=!supported>{lbl}</option> }
                })
                .collect_view();
            let on_task = move |ev: leptos::ev::Event| {
                let v = event_target_value(&ev);
                a.settings.update(|s| s.task = v);
                state::save_settings();
            };
            view! {
                <div class="scrim" on:click=move |_| close()></div>
                <div class="pop" role="dialog" aria-labelledby="pop-t" on:keydown=move |e: KeyboardEvent| if e.key() == "Escape" { close() }>
                    <div class="head">
                        <span class="dot on" aria-hidden="true"></span>
                        <h2 id="pop-t">{t("Imprimante")}</h2>
                        <button class="icon-btn bare" aria-label=t("Fermer") title=t("Fermer") on:click=move |_| close() autofocus>{icon("x")}</button>
                    </div>
                    <div class="body">
                        <ul class="spec-list">
                            <li><span class="k">{t("État")}</span><span class="v"><span class="st ok">{t("Connectée")}</span></span></li>
                            <li><span class="k">{t("Modèle")}</span><span class="v">{model}" "<span class="muted">{format!("· {}", p.name)}</span></span></li>
                            <li><span class="k">{t("Tâche d'impression")}</span><span class="v">{task_txt}" "<span class="muted">{task_note}</span></span></li>
                            <li class="bat">
                                <span class="row"><span class="k">{t("Batterie")}</span><span class="v" class:warn-text=low>{bat.map(|b| format!("{b} %")).unwrap_or_else(|| "—".into())}</span></span>
                                <div class="track" class:low=low role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow=bat.unwrap_or(0).to_string() aria-label=t("Batterie")>
                                    <i style:width=format!("{}%", bat.unwrap_or(0))></i>
                                </div>
                            </li>
                        </ul>
                        <div class="form-row">
                            <span class="lbl" id="dens-l">{t("Densité (noirceur)")}</span>
                            <div class="btn-group big" role="group" aria-labelledby="dens-l">{densities}</div>
                            <span class="aide">{aide}</span>
                        </div>
                        <details open=!task_forced.is_empty()>
                            <summary>{icon_cls("right", "ico-sm")}{t("Avancé : forcer la tâche d'impression")}</summary>
                            <div class="form-row mt6">
                                <label for="task">{t("Tâche d'impression")}</label>
                                <select id="task" class="input" on:change=on_task>
                                    <option value="" selected=task_forced.is_empty()>{t("Auto (détectée)")}</option>
                                    {options}
                                </select>
                                <span class="aide">{t("Seulement si la détection échoue.")}</span>
                            </div>
                        </details>
                    </div>
                    <div class="foot">
                        <button class="btn btn-danger flex1" on:click=move |_| {
                            close();
                            spawn_local(printer::disconnect());
                        }>{icon("bt")}{t("Déconnecter")}</button>
                    </div>
                </div>
            }
        })
    }
}

/// Piège le focus dans un dialogue (Tab / Maj+Tab) et ferme sur Échap.
fn trap(ev: &KeyboardEvent, on_escape: impl Fn()) {
    if ev.key() == "Escape" {
        ev.prevent_default();
        on_escape();
        return;
    }
    if ev.key() != "Tab" {
        return;
    }
    let Some(root) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
    let Ok(list) = root.query_selector_all("button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea, a[href]") else { return };
    let n = list.length();
    if n == 0 {
        return;
    }
    let first = list.get(0).and_then(|x| x.dyn_into::<web_sys::HtmlElement>().ok());
    let last = list.get(n - 1).and_then(|x| x.dyn_into::<web_sys::HtmlElement>().ok());
    let active = crate::platform::document().active_element();
    let (Some(first), Some(last)) = (first, last) else { return };
    let is = |e: &web_sys::HtmlElement| active.as_ref().is_some_and(|a| a == e.unchecked_ref::<web_sys::Element>());
    if ev.shift_key() && is(&first) {
        ev.prevent_default();
        let _ = last.focus();
    } else if !ev.shift_key() && is(&last) {
        ev.prevent_default();
        let _ = first.focus();
    }
}

/// Dialogue « Choisir l'imprimante » (appli installée) : recherche 5 s, liste au fil de l'eau.
pub fn picker() -> impl IntoView {
    let a = app();
    let found: RwSignal<Vec<FoundPrinter>> = RwSignal::new(Vec::new());
    let scanning = RwSignal::new(false);
    let error: RwSignal<Option<String>> = RwSignal::new(None);
    let gen = RwSignal::new(0u32);
    let start = move || {
        found.set(Vec::new());
        error.set(None);
        scanning.set(true);
        gen.update(|g| *g += 1);
        let my = gen.get_untracked();
        spawn_local(async move {
            let r = ble::scan(5000, move |l| {
                if gen.get_untracked() == my {
                    found.set(l);
                }
            })
            .await;
            if gen.get_untracked() != my {
                return;
            }
            match r {
                Ok(l) => found.set(l),
                Err(e) => error.set(Some(e)),
            }
            scanning.set(false);
        });
    };
    Effect::new(move |prev: Option<bool>| {
        let open = a.picker_open.get();
        if open && prev != Some(true) {
            start();
        }
        open
    });
    let close = move || {
        gen.update(|g| *g += 1);
        scanning.set(false);
        a.picker_open.set(false);
        spawn_local(ble::cancel_scan());
    };
    let choose = move |f: FoundPrinter| {
        close();
        spawn_local(printer::connect(Some(f)));
    };
    let status = move || {
        if let Some(e) = error.get() {
            return view! { <div class="scan err" role="status">{icon("alert")}{tp("Recherche impossible : {e}", &[("e", e)])}</div> }.into_any();
        }
        let n = found.with(Vec::len);
        if scanning.get() {
            let txt = if n > 0 { tp("Recherche des imprimantes… {n} trouvée(s)", &[("n", n.to_string())]) } else { t("Recherche des imprimantes…") };
            view! { <div class="scan" role="status">{icon_cls("spinner", "spin")}{txt}</div> }.into_any()
        } else if n == 0 {
            view! { <div class="scan" role="status">{icon("alert")}{t("Aucune imprimante trouvée : est-elle allumée et à portée ?")}</div> }.into_any()
        } else {
            view! { <div class="scan" role="status">{icon("check")}{tp("{n} imprimante(s) trouvée(s).", &[("n", n.to_string())])}</div> }.into_any()
        }
    };
    let list_keys = move |ev: KeyboardEvent| {
        let k = ev.key();
        if k != "ArrowDown" && k != "ArrowUp" {
            return;
        }
        ev.prevent_default();
        let Some(root) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
        let Ok(items) = root.query_selector_all(".pk-item") else { return };
        let active = crate::platform::document().active_element();
        let n = items.length();
        let mut idx: i64 = -1;
        for i in 0..n {
            if let (Some(it), Some(ac)) = (items.get(i), active.as_ref()) {
                if it.unchecked_ref::<web_sys::Element>() == ac {
                    idx = i64::from(i);
                }
            }
        }
        let next = if k == "ArrowDown" { (idx + 1).min(i64::from(n) - 1) } else { (idx - 1).max(0) };
        if let Some(el) = items.get(next as u32).and_then(|x| x.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = el.focus();
        }
    };
    move || {
        a.picker_open.get().then(|| {
            let last = crate::platform::ls_get(ble::LAST_PRINTER_KEY);
            view! {
                <div class="voile" on:click=move |e: leptos::ev::MouseEvent| {
                    if e.target() == e.current_target() { close() }
                }>
                    <div class="dialogue" role="dialog" aria-modal="true" aria-labelledby="pk-t" on:keydown=move |e: KeyboardEvent| trap(&e, close)>
                        <div class="head">{icon_cls("bt", "ico-cyan")}<h2 id="pk-t">{t("Choisir l'imprimante")}</h2></div>
                        <div class="body">
                            <div>{t("Allumer la D110 (sans l'appairer dans les réglages Bluetooth), puis la toucher dans la liste.")}</div>
                            <div class="mt12">{status}</div>
                            <div class="pk-list" on:keydown=list_keys>
                                <For each=move || found.get() key=|f| f.address.clone() let:f>
                                    {
                                        let is_last = last.as_deref() == Some(f.address.as_str());
                                        let bars = signal_bars(f.rssi);
                                        let sub = if is_last {
                                            tp("dernière utilisée · signal {s} dBm", &[("s", f.rssi.to_string().replace('-', "−"))])
                                        } else {
                                            tp("signal {s} dBm", &[("s", f.rssi.to_string().replace('-', "−"))])
                                        };
                                        let name = f.name.clone();
                                        let ff = f.clone();
                                        view! {
                                            <button class="pk-item" on:click=move |_| choose(ff.clone())>
                                                <svg class="ico" class:ico-cyan=is_last class:label-ico=!is_last aria-hidden="true" inner_html={"<use href=\"#i-printer\"></use>"}></svg>
                                                <span class="t"><b>{name}</b><small>{sub}</small></span>
                                                <span class=format!("sig s{bars}") aria-hidden="true"><i></i><i></i><i></i><i></i></span>
                                            </button>
                                        }
                                    }
                                </For>
                            </div>
                        </div>
                        <div class="foot">
                            <button class="btn btn-ghost" on:click=move |_| close() autofocus>{t("Annuler")}</button>
                            <button class="btn btn-outline" disabled=move || scanning.get() on:click=move |_| start()>{icon("refresh")}{t("Rechercher à nouveau")}</button>
                        </div>
                    </div>
                </div>
            }
        })
    }
}

/// Dialogues de confirmation (supprimer un modèle, effacer l'historique, fermer l'éditeur sans enregistrer).
pub fn confirm_dialog() -> impl IntoView {
    let a = app();
    let cancel = move || a.confirm.set(None);
    let node = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if a.confirm.with(Option::is_some) {
            if let Some(b) = node.get() {
                let _ = b.focus();
            }
        }
    });
    move || {
        a.confirm.get().map(|c| {
            let (title, body, action): (String, AnyView, String) = match &c {
                Confirm::DeleteTemplate { name, .. } => {
                    let full = t("Supprimer le modèle {nom} ? Les impressions passées restent réimprimables depuis l'historique.");
                    let (before, after) = full.split_once("{nom}").map(|(x, y)| (x.to_string(), y.to_string())).unwrap_or((full.clone(), String::new()));
                    (t("Supprimer le modèle"), view! { <span>{before}<span class="mot">{name.clone()}</span>{after}</span> }.into_any(), t("Supprimer"))
                }
                Confirm::ClearHistory { n } => (
                    t("Effacer l'historique"),
                    view! { <span>{tp("Effacer tout l'historique des impressions ? {n} impressions seront supprimées de cet appareil.", &[("n", n.to_string())])}</span> }.into_any(),
                    t("Tout effacer"),
                ),
                Confirm::CloseEditor => (
                    t("Fermer sans enregistrer ?"),
                    view! { <span>{t("Les modifications de ce modèle seront perdues.")}</span> }.into_any(),
                    t("Fermer sans enregistrer"),
                ),
            };
            let icon_name = if matches!(c, Confirm::CloseEditor) { "alert" } else { "trash" };
            let c2 = c.clone();
            let run = move |_| {
                a.confirm.set(None);
                match c2.clone() {
                    Confirm::DeleteTemplate { id, name } => spawn_local(async move {
                        match state::delete_template(&id).await {
                            Ok(()) => state::toast(ToastKind::Ok, tp("Modèle « {nom} » supprimé.", &[("nom", name)])),
                            Err(e) => state::toast(ToastKind::Err, e),
                        }
                    }),
                    Confirm::ClearHistory { .. } => spawn_local(async {
                        if let Err(e) = crate::idb::clear(crate::idb::HISTORY).await {
                            state::toast(ToastKind::Err, e);
                        }
                        state::reload_history().await;
                    }),
                    Confirm::CloseEditor => {
                        a.editing.set(None);
                        state::go(Route::Templates);
                    }
                }
            };
            view! {
                <div class="voile" on:click=move |e: leptos::ev::MouseEvent| if e.target() == e.current_target() { cancel() }>
                    <div class="dialogue" class:danger=!matches!(c, Confirm::CloseEditor) role="alertdialog" aria-modal="true" aria-labelledby="cf-t" aria-describedby="cf-d"
                        on:keydown=move |e: KeyboardEvent| trap(&e, cancel)>
                        <div class="head"><svg class="ico danger-ico" aria-hidden="true" inner_html=format!("<use href=\"#i-{icon_name}\"></use>")></svg><h2 id="cf-t">{title}</h2></div>
                        <div class="body" id="cf-d">{body}</div>
                        <div class="foot">
                            <button node_ref=node class="btn btn-ghost" on:click=move |_| cancel()>{t("Annuler")}</button>
                            <button class="btn btn-danger-fill" on:click=run>{action}</button>
                        </div>
                    </div>
                </div>
            }
        })
    }
}

/// Premier lancement : accord pour la recherche automatique des mises à jour (SignPath : aucune requête réseau
/// sans demande de l'utilisateur). Échap = Non.
pub fn maj_consent() -> impl IntoView {
    let a = app();
    let show = Memo::new(move |_| a.ready.get() && a.maj.with(|m| m.auto.is_none()) && a.confirm.with(Option::is_none) && !a.picker_open.get());
    let node = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if show.get() {
            if let Some(b) = node.get() {
                let _ = b.focus();
            }
        }
    });
    move || {
        show.get().then(|| {
            view! {
                <div class="voile">
                    <div class="dialogue" role="alertdialog" aria-modal="true" aria-labelledby="mc-t" aria-describedby="mc-d"
                        on:keydown=move |e: KeyboardEvent| trap(&e, || crate::update::set_auto(false))>
                        <div class="head">{icon_cls("refresh", "ico-cyan")}<h2 id="mc-t">{t("Mises à jour")}</h2></div>
                        <div class="body" id="mc-d">{t("Rechercher automatiquement les mises à jour toutes les 24 h ? kabel contactera GitHub (github.com), sans rien envoyer de vos données.")}</div>
                        <div class="foot">
                            <button node_ref=node class="btn btn-ghost" on:click=move |_| crate::update::set_auto(false)>{t("Non")}</button>
                            <button class="btn btn-primary" on:click=move |_| crate::update::set_auto(true)>{t("Oui")}</button>
                        </div>
                    </div>
                </div>
            }
        })
    }
}

/// Toasts (coin bas-droit ; au-dessus de la barre d'actions sur téléphone).
pub fn toasts() -> impl IntoView {
    let a = app();
    view! {
        <div class="toasts" role="status" aria-live="polite">
            <For each=move || a.toasts.get() key=|x| x.id let:x>
                {
                    let (cls, ic) = match x.kind {
                        ToastKind::Info => ("toast", "info"),
                        ToastKind::Ok => ("toast ok", "check"),
                        ToastKind::Warn => ("toast warn", "alert"),
                        ToastKind::Err => ("toast err", "x"),
                    };
                    let id = x.id;
                    view! {
                        <div class=cls on:click=move |_| a.toasts.update(|l| l.retain(|y| y.id != id))>
                            <svg class="ico" aria-hidden="true" inner_html=format!("<use href=\"#i-{ic}\"></use>")></svg>
                            <span>{x.text.clone()}</span>
                        </div>
                    }
                }
            </For>
        </div>
    }
}
