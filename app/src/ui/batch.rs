// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vue « Lot » (SPEC §6.2) : CSV / lignes collées / plages ou numérotation → une étiquette par ligne.

use super::common::{empty_state, icon, mini_label, progress_bar};
use crate::i18n::{msg, t, tp};
use crate::model::series_preview;
use crate::printer;
use crate::state::{self, app, Batch, Link, Origin, ToastKind};
use kabel_core::series::{build_batch, sequence, BatchOptions, MAX_SERIES};
use kabel_core::types::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

/// Miniatures affichées au plus.
const THUMBS_MAX: usize = 120;

pub fn view() -> impl IntoView {
    let a = app();
    let cur = Memo::new(move |_| state::current());
    // modèle du lot : celui des lignes, sinon le modèle courant
    let tpl = Memo::new(move |_| {
        let id = a.batch.with(|b| b.template_id.clone());
        a.templates.with(|l| l.iter().find(|t| t.id == id).cloned()).unwrap_or_else(|| cur.get())
    });
    let numbering = RwSignal::new(false);
    let text = RwSignal::new(String::new());
    // exemple affiché dans la zone vide : en-tête = clés du modèle, puis une ligne d'exemple et une plage
    let sample = Memo::new(move |_| tpl.with(crate::model::batch_sample));
    let header = RwSignal::new(true);
    let expand = RwSignal::new(true);
    let replace = RwSignal::new(true);
    let seq_field = RwSignal::new(String::new());
    let seq_start = RwSignal::new("1".to_string());
    let seq_count = RwSignal::new("24".to_string());
    let seq_pattern = RwSignal::new("cable-{n:3}".to_string());

    // champ numéroté par défaut : le dernier du modèle (port, n° de câble…)
    Effect::new(move |_| {
        let keys: Vec<String> = cur.with(|t| t.fields.iter().map(|f| f.key.clone()).collect());
        if !keys.contains(&seq_field.get_untracked()) {
            seq_field.set(keys.last().cloned().unwrap_or_default());
        }
    });

    let apply = move |rows: Vec<Values>, warnings: Vec<String>| {
        let t = cur.get_untracked();
        let n = rows.len();
        a.batch.update(|b| {
            if replace.get_untracked() || b.template_id != t.id {
                *b = Batch { template_id: t.id.clone(), rows: Vec::new() };
            }
            b.rows.extend(rows);
        });
        for w in warnings {
            state::toast(ToastKind::Warn, w);
        }
        state::toast(if n > 0 { ToastKind::Ok } else { ToastKind::Err }, tp("{n} étiquette(s) ajoutée(s) au lot.", &[("n", n.to_string())]));
    };
    let generate = move || {
        let t = cur.get_untracked();
        let opt = BatchOptions {
            keys: t.fields.iter().map(|f| f.key.clone()).collect(),
            header: header.get_untracked(),
            expand: expand.get_untracked(),
            base: Some(state::values_for(&t)),
        };
        match build_batch(&text.get_untracked(), &opt) {
            Ok(r) => apply(r.rows, r.warnings.iter().map(msg).collect()),
            Err(e) => state::toast(ToastKind::Err, msg(&e)),
        }
    };
    let open_csv = move || {
        spawn_local(async move {
            match crate::platform::pick_text_file(".csv,.txt,text/csv,text/plain", 5_000_000.0).await {
                Some(Ok(s)) => {
                    text.set(s);
                    header.set(true);
                }
                Some(Err(_)) => state::toast(ToastKind::Err, t("Fichier trop gros (5 Mo maximum).")),
                None => {}
            }
        });
    };
    let seq_values = Memo::new(move |_| {
        let start = crate::model::parse_num(&seq_start.get()).unwrap_or(1.0).round();
        let count = crate::model::parse_num(&seq_count.get()).unwrap_or(1.0).round();
        sequence(&seq_pattern.get(), start, count).map_err(|e| msg(&e))
    });
    let number = move || match seq_values.get_untracked() {
        Ok(vals) => {
            let t = cur.get_untracked();
            let base = state::values_for(&t);
            let key = seq_field.get_untracked();
            let rows = vals
                .into_iter()
                .map(|v| {
                    let mut r = base.clone();
                    r.insert(key.clone(), v);
                    r
                })
                .collect();
            apply(rows, Vec::new());
        }
        Err(e) => state::toast(ToastKind::Err, e),
    };

    let busy = Signal::derive(move || a.progress.with(Option::is_some));
    let connected = Signal::derive(move || a.printer.with(|p| p.connected()));
    let n_rows = Signal::derive(move || a.batch.with(|b| b.rows.len()));
    let copies = Signal::derive(move || a.settings.with(|s| s.copies()));
    let print = move || {
        if busy.get_untracked() {
            state::toast(ToastKind::Err, t("Impression déjà en cours."));
            return;
        }
        let rows = a.batch.with_untracked(|b| b.rows.clone());
        let t = tpl.get_untracked();
        spawn_local(async move {
            printer::print_rows(t, rows, copies.get_untracked(), Origin::Batch).await;
        });
    };
    let clear = move || a.batch.update(|b| b.rows.clear());
    let print_btn = move |sm: bool| {
        let cls = if sm { "btn btn-primary btn-sm" } else { "btn btn-primary" };
        if busy.get() {
            view! { <button class=cls disabled>{super::common::icon_cls("spinner", "spin")}{t("Impression…")}</button> }.into_any()
        } else if !connected.get() && n_rows.get() > 0 && a.printer.with(|p| p.link != Link::NoBluetooth) && sm {
            view! { <button class="btn btn-outline btn-sm" on:click=|_| printer::connect_clicked()>{icon("bt")}{t("Connecter l'imprimante")}</button> }.into_any()
        } else {
            let lbl = if sm { t("Imprimer le lot") } else { tp("Imprimer le lot ({n})", &[("n", n_rows.get().to_string())]) };
            let dis = n_rows.get() == 0 || !connected.get();
            view! { <button class=cls disabled=dis on:click=move |_| print()>{icon("printer")}{lbl}</button> }.into_any()
        }
    };
    let progress = Signal::derive(move || a.progress.get().filter(|p| p.origin == Origin::Batch));

    let keys_note = move || {
        let keys: Vec<String> = cur.with(|t| t.fields.iter().map(|f| f.key.clone()).collect());
        let cols = if keys.is_empty() {
            view! { <span>{t("(aucun champ)")}</span> }.into_any()
        } else {
            keys.into_iter()
                .enumerate()
                .map(|(i, k)| view! { {(i > 0).then_some(" ; ")}<span class="kbd">{k}</span> })
                .collect_view()
                .into_any()
        };
        view! {
            <div class="note">
                {t("Colonnes :")}" "{cols}". "{t("Champs absents = valeurs de la vue Étiquette.")}" "
                {t("Plages :")}" "<span class="kbd">"Gi1/0/1-48"</span>", "<span class="kbd">"01-24"</span>", "<span class="kbd">"esx-01a-d"</span>"."
            </div>
        }
    };
    let rows_view = move || {
        let tm = tpl.get();
        let rows = a.batch.with(|b| b.rows.clone());
        let n = rows.len();
        let keys: Vec<String> = tm.fields.iter().map(|f| f.key.clone()).collect();
        let items = rows
            .into_iter()
            .take(THUMBS_MAX)
            .enumerate()
            .map(|(i, r)| {
                let warn: Vec<String> = kabel_core::render_label(&tm, &r).warnings.iter().map(msg).collect();
                let vals: Vec<String> = keys.iter().filter_map(|k| r.get(k).cloned()).filter(|v| !v.is_empty()).collect();
                let has_warn = !warn.is_empty();
                let wtxt = warn.join(" ");
                view! {
                    <tr class:has-warn=has_warn>
                        <td class="num">{i + 1}</td>
                        <td>{mini_label(tm.clone(), r.clone(), 0.6)}</td>
                        <td>
                            <span class="mono">{vals.join(" · ")}</span>
                            {has_warn.then(|| view! { <div class="sub warn-text">{format!("⚠ {wtxt}")}</div> })}
                        </td>
                        <td class="act">
                            <button class="icon-btn danger" aria-label=tp("Retirer l'étiquette {i}", &[("i", (i + 1).to_string())]) title=t("Retirer")
                                on:click=move |_| a.batch.update(|b| { if i < b.rows.len() { b.rows.remove(i); } })>{icon("x")}</button>
                        </td>
                    </tr>
                }
            })
            .collect_view();
        let foot = if n > THUMBS_MAX {
            tp("{n} étiquettes · aperçu des {max} premières au plus", &[("n", n.to_string()), ("max", THUMBS_MAX.to_string())])
        } else {
            state::n_labels(n)
        };
        view! {
            <div class="body flush">
                <div class="table-wrap">
                    <table class="tbl">
                        <thead><tr><th class="num">{t("N°")}</th><th>{t("Aperçu")}</th><th>{t("Valeurs")}</th><th class="act"><span class="sr">{t("Actions")}</span></th></tr></thead>
                        <tbody>{items}</tbody>
                    </table>
                </div>
                <div class="muted tbl-foot">{foot}</div>
            </div>
        }
    };
    let title = move || {
        let n = n_rows.get();
        if n == 0 {
            t("Lot vide")
        } else {
            format!("{} — {} × {}", tpl.with(|t| t.name.clone()), state::n_labels(n), state::n_copies(copies.get() as usize))
        }
    };

    view! {
        <div class="page-head">
            <div>
                <h1 id="h-lot">{t("Lot")}</h1>
                <div class="sub">{t("Une étiquette par ligne : CSV, lignes collées, plages ou numérotation.")}</div>
            </div>
        </div>
        <div class="lot-grid">
            <div>
                <div class="panel">
                    <div class="head">{icon("file")}<h2>{t("Source")}</h2>
                        <div class="right">{move || {
                            let full = tp("Modèle : {nom}", &[("nom", "\u{1}".into())]);
                            let (b, e) = full.split_once('\u{1}').map(|(x, y)| (x.to_string(), y.to_string())).unwrap_or((full.clone(), String::new()));
                            view! { {b}<b class="strong-title">{cur.with(|t| t.name.clone())}</b>{e} }
                        }}</div>
                    </div>
                    <nav class="subtabs" aria-label=t("Source du lot")>
                        <a href="#/lot" class:active=move || !numbering.get() aria-current=move || (!numbering.get()).then_some("page")
                            on:click=move |e| { e.prevent_default(); numbering.set(false) }>{t("CSV ou lignes collées")}</a>
                        <a href="#/lot" class:active=move || numbering.get() aria-current=move || numbering.get().then_some("page")
                            on:click=move |e| { e.prevent_default(); numbering.set(true) }>{t("Numérotation")}</a>
                    </nav>
                    <div class="body stack g12" hidden=move || numbering.get()>
                        {keys_note}
                        <div class="form-row">
                            <label for="csv">{t("Lignes (séparateur ; ou ,)")}</label>
                            <textarea id="csv" class="input" spellcheck="false" placeholder=move || sample.get() prop:value=move || text.get() on:input=move |e| text.set(event_target_value(&e))></textarea>
                        </div>
                        <div>
                            <label class="check"><input type="checkbox" prop:checked=move || header.get() on:change=move |e| header.set(event_target_checked(&e))/>{t("1re ligne = noms des champs")}</label>
                            <label class="check"><input type="checkbox" prop:checked=move || expand.get() on:change=move |e| expand.set(event_target_checked(&e))/>{t("Développer les plages")}</label>
                            <label class="check"><input type="checkbox" prop:checked=move || replace.get() on:change=move |e| replace.set(event_target_checked(&e))/>{t("Remplacer le lot")}</label>
                        </div>
                        <div class="form-actions">
                            <button class="btn btn-ghost" on:click=move |_| open_csv()>{icon("upload")}{t("Ouvrir un CSV…")}</button>
                            <button class="btn btn-primary ml-auto" on:click=move |_| generate()>{t("Générer le lot")}</button>
                        </div>
                    </div>
                    <div class="body stack g12" hidden=move || !numbering.get()>
                        <div class="form-grid g3">
                            <div class="form-row">
                                <label for="n-f">{t("Champ")}</label>
                                <select id="n-f" class="input" on:change=move |e| seq_field.set(event_target_value(&e))>
                                    {move || cur.get().fields.into_iter().map(|f| {
                                        let k = f.key.clone();
                                        view! { <option value=f.key.clone() selected=move || seq_field.get() == k>{f.label.clone()}</option> }
                                    }).collect_view()}
                                </select>
                            </div>
                            <div class="form-row"><label for="n-s">{t("Début")}</label>
                                <input id="n-s" class="input mono" inputmode="numeric" prop:value=move || seq_start.get() on:input=move |e| seq_start.set(event_target_value(&e))/></div>
                            <div class="form-row"><label for="n-c">{t("Nombre")}</label>
                                <input id="n-c" class="input mono" inputmode="numeric" prop:value=move || seq_count.get() on:input=move |e| seq_count.set(event_target_value(&e))/>
                                <span class="aide">{tp("1 à {max}", &[("max", MAX_SERIES.to_string())])}</span></div>
                            <div class="form-row wide"><label for="n-m">{t("Motif")}</label>
                                <input id="n-m" class="input mono" spellcheck="false" prop:value=move || seq_pattern.get() on:input=move |e| seq_pattern.set(event_target_value(&e))/>
                                <span class="aide">{t("{n} = numéro, {n:3} = sur 3 chiffres (001, 002…)")}</span></div>
                        </div>
                        {move || match seq_values.get() {
                            Ok(v) => view! { <div class="note">{tp("Aperçu : {liste}", &[("liste", series_preview(&v))])}</div> }.into_any(),
                            Err(e) => view! { <div class="note warn">{e}</div> }.into_any(),
                        }}
                        <div class="form-actions"><button class="btn btn-primary ml-auto" disabled=move || seq_values.with(Result::is_err) on:click=move |_| number()>{t("Numéroter")}</button></div>
                    </div>
                </div>
            </div>
            <div>
                <div class="panel lot-cards">
                    <div class="head">
                        {icon("batch")}<h2>{title}</h2>
                        <div class="right desk-only">
                            {move || (n_rows.get() > 0).then(|| view! { <button class="btn btn-ghost btn-sm" on:click=move |_| clear()>{icon("trash")}{t("Vider")}</button> })}
                            {move || print_btn(true)}
                        </div>
                    </div>
                    {move || progress.get().is_some().then(|| view! { <div class="body pb0">{progress_bar(progress)}</div> })}
                    {move || if n_rows.get() == 0 {
                        empty_state("batch", t("Lot vide"), t("Ajouter depuis l'onglet Étiquette, coller un CSV ou numéroter.")).into_any()
                    } else {
                        rows_view().into_any()
                    }}
                </div>
            </div>
        </div>
        <div class="actionbar" hidden=move || n_rows.get() == 0>
            <button class="btn btn-ghost" on:click=move |_| clear()>{t("Vider")}</button>
            {move || print_btn(false)}
        </div>
    }
}
