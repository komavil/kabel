// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vue « Historique » (SPEC §6.5) : impressions passées (IndexedDB), réimpression, ouverture, effacement.

use super::common::{icon, icon_cls, mini_label, progress_bar};
use crate::i18n::{lang, t, tp};
use crate::platform::local_date;
use crate::printer;
use crate::state::{self, app, Batch, Confirm, Origin, Route, ToastKind};
use kabel_core::types::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

fn resume(e: &HistoryEntry) -> String {
    let first = e.rows.first().cloned().unwrap_or_default();
    let keys: Vec<String> = e.template.fields.iter().map(|f| f.key.clone()).collect();
    let mut vals: Vec<String> = keys.iter().filter_map(|k| first.get(k).cloned()).filter(|v| !v.is_empty()).collect();
    if vals.is_empty() {
        vals = first.values().filter(|v| !v.is_empty()).cloned().collect();
    }
    vals.into_iter().take(3).collect::<Vec<_>>().join(" · ")
}

fn open(e: &HistoryEntry) {
    let a = app();
    if state::template_by_id(&e.template.id).is_none() {
        state::toast(ToastKind::Err, tp("Le modèle « {nom} » n'existe plus : seule la réimpression à l'identique est possible.", &[("nom", e.template_name.clone())]));
        return;
    }
    if e.rows.len() > 1 {
        a.batch.set(Batch { template_id: e.template.id.clone(), rows: e.rows.clone() });
        state::go(Route::Batch);
    } else {
        state::load_values(&e.template, &e.rows.first().cloned().unwrap_or_default());
        state::go(Route::Label);
    }
}

fn actions(e: HistoryEntry) -> impl IntoView {
    let a = app();
    let id = e.id.unwrap_or(0);
    let busy = Signal::derive(move || a.progress.with(Option::is_some));
    let mine = Signal::derive(move || a.progress.with(|p| p.as_ref().is_some_and(|p| p.origin == Origin::History(id))));
    let connected = Signal::derive(move || a.printer.with(|p| p.connected()));
    let e1 = e.clone();
    let e2 = e.clone();
    let reprint = move |_| {
        if !connected.get_untracked() {
            state::toast(ToastKind::Err, t("Connecter d'abord l'imprimante (bouton « Connecter » en haut)."));
            return;
        }
        let e = e1.clone();
        spawn_local(async move {
            printer::print_rows(e.template.clone(), e.rows.clone(), e.copies, Origin::History(id)).await;
        });
    };
    let many = e.rows.len() > 1;
    view! {
        <button class="btn btn-primary btn-sm" disabled=move || busy.get() on:click=reprint>
            {move || if mine.get() { icon_cls("spinner", "spin").into_any() } else { icon("printer").into_any() }}
            {move || if mine.get() { t("Impression…") } else { t("Réimprimer") }}
        </button>
        <button class="btn btn-ghost btn-sm" on:click=move |_| open(&e2)>{if many { t("Ouvrir dans Lot") } else { t("Ouvrir") }}</button>
        <button class="icon-btn danger" aria-label=t("Supprimer de l'historique") title=t("Supprimer de l'historique")
            on:click=move |_| spawn_local(async move {
                if let Err(er) = crate::idb::delete_num(crate::idb::HISTORY, id).await {
                    state::toast(ToastKind::Err, er);
                }
                state::reload_history().await;
            })>{icon("x")}</button>
    }
}

pub fn view() -> impl IntoView {
    let a = app();
    let n = Signal::derive(move || a.history.with(Vec::len));
    let locale = lang().locale().to_string();
    let progress = Signal::derive(move || a.progress.get().filter(|p| matches!(p.origin, Origin::History(_))));
    let date = move |e: &HistoryEntry| local_date(&e.date.clone().into(), &locale);
    let table = {
        let date = date.clone();
        move || {
            a.history
                .get()
                .into_iter()
                .map(|e| {
                    let res = resume(&e);
                    let u11 = crate::model::is_u11(&e.template.size);
                    let d = date(&e);
                    let sub = tp("densité {d} · {imprimante}", &[("d", e.density.to_string()), ("imprimante", e.printer.clone().unwrap_or_else(|| "—".into()))]);
                    view! {
                        <tr>
                            <td>{mini_label(e.template.clone(), e.rows.first().cloned().unwrap_or_default(), if u11 { 0.22 } else { 0.45 })}</td>
                            <td class="h-what"><div>{e.template_name.clone()}</div><div class="sub mono ell" title=res.clone()>{res.clone()}</div></td>
                            <td class="num">{format!("{} × {}", e.rows.len(), e.copies)}</td>
                            <td class="nowrap">{d}<div class="sub">{sub}</div></td>
                            <td class="act"><div class="h-acts">{actions(e.clone())}</div></td>
                        </tr>
                    }
                })
                .collect_view()
        }
    };
    let cards = move || {
        a.history
            .get()
            .into_iter()
            .map(|e| {
                let res = resume(&e);
                let u11 = crate::model::is_u11(&e.template.size);
                let d = date(&e);
                view! {
                    <article class="hist-card">
                        <div class="hc-head"><b>{format!("{} — {} × {}", e.template_name, e.rows.len(), e.copies)}</b><span class="muted">{d}</span></div>
                        <div class="ov-h">{mini_label(e.template.clone(), e.rows.first().cloned().unwrap_or_default(), if u11 { 0.36 } else { 0.75 })}</div>
                        <div class="muted mono">{res}</div>
                        <div class="muted">{tp("densité {d} · {imprimante}", &[("d", e.density.to_string()), ("imprimante", e.printer.clone().unwrap_or_else(|| "—".into()))])}</div>
                        <div class="h-acts">{actions(e.clone())}</div>
                    </article>
                }
            })
            .collect_view()
    };
    view! {
        <div class="page-head">
            <div>
                <h1 id="h-his">{t("Historique")}</h1>
                <div class="sub">{t("Historique local (500 dernières impressions), sur cet appareil seulement.")}</div>
            </div>
            {move || (n.get() > 0).then(|| view! {
                <div class="actions keep">
                    <button class="btn btn-danger" on:click=move |_| a.confirm.set(Some(Confirm::ClearHistory { n: n.get_untracked() }))>{icon("trash")}{t("Tout effacer")}</button>
                </div>
            })}
        </div>
        {move || a.history_error.get().map(|e| view! { <div class="note warn">{tp("Historique illisible : {e}", &[("e", e)])}</div> })}
        <div class="mb12">{progress_bar(progress)}</div>
        {move || if n.get() == 0 {
            view! {
                <div class="panel">
                    <div class="vide">
                        {icon("hist")}
                        <b>{t("Aucune impression pour l'instant.")}</b>
                        <span>{t("Chaque impression réussie s'ajoute ici, avec une copie du modèle pour la réimprimer à l'identique.")}</span>
                        <a class="btn btn-outline" href="#/etiquette">{t("Aller à Étiquette")}</a>
                    </div>
                </div>
            }.into_any()
        } else {
            let table = table.clone();
            let cards = cards.clone();
            view! {
                <div class="panel">
                    <div class="body flush tbl-cards-src">
                        <div class="table-wrap">
                            <table class="tbl">
                                <thead><tr><th>{t("Aperçu")}</th><th>{t("Impression")}</th><th class="num">{t("Étiquettes")}</th><th>{t("Date")}</th><th class="act"><span class="sr">{t("Actions")}</span></th></tr></thead>
                                <tbody>{table}</tbody>
                            </table>
                        </div>
                    </div>
                    <div class="hist-cards body">{cards}</div>
                </div>
            }.into_any()
        }}
    }
}
