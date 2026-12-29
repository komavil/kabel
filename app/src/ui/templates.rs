// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vue « Modèles » (SPEC §6.3) : cartes, utiliser, copier / modifier, exporter, supprimer, nouveau, importer.

use super::common::{icon, mini_label};
use crate::i18n::{lang, msg, t, tp};
use crate::model::{size_badge, template_disc};
use crate::platform::{download, new_id};
use crate::state::{self, app, Confirm, Editing, Route, ToastKind};
use kabel_core::fields::example_values;
use kabel_core::formats::format_size;
use kabel_core::templates::{clone_template, export_templates, parse_template_file};
use kabel_core::types::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

/// Ouvre l'éditeur sur un modèle.
pub fn edit(tpl: Template, is_new: bool) {
    app().editing.set(Some(Editing { tpl, is_new, dirty: is_new, selected: None, zone: Zone::Face, name_error: false }));
    state::go(Route::Editor);
}

/// Nouveau modèle : 12 × 40 mm, un texte `{{texte}}` (comme kabel 1.x).
pub fn new_template() -> Template {
    let size = format_size("12x40").expect("format 12x40");
    let el = crate::model::new_element("text", size.length_mm, size.width_mm, new_id(), "texte");
    kabel_core::fields::sync_fields(Template {
        schema: "kabel/1".into(),
        id: new_id(),
        name: t("Nouveau modèle"),
        description: None,
        builtin: None,
        size,
        fields: Vec::new(),
        elements: vec![el],
    })
}

fn safe_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let n = n.trim_matches('-').to_string();
    if n.is_empty() {
        "modele".into()
    } else {
        n
    }
}

fn export(list: &[Template], name: &str) {
    download(name, export_templates(list).as_bytes(), "application/json");
}

pub fn view() -> impl IntoView {
    let a = app();
    let counts = move || {
        a.templates.with(|l| {
            let f = l.iter().filter(|t| t.builtin == Some(true)).count();
            (l.len(), f, l.len() - f)
        })
    };
    let import = move || {
        spawn_local(async move {
            match crate::platform::pick_text_file(".json,application/json", 2_000_000.0).await {
                Some(Ok(text)) => {
                    let mut idgen = new_id;
                    match parse_template_file(&text, &mut idgen) {
                        Ok(list) => {
                            let n = list.len();
                            let existing: Vec<String> = a.templates.with_untracked(|l| l.iter().map(|t| t.id.clone()).collect());
                            for mut tpl in list {
                                if existing.contains(&tpl.id) && state::template_by_id(&tpl.id).is_some_and(|x| x.builtin == Some(true)) {
                                    tpl.id = new_id();
                                }
                                if let Err(e) = state::save_template(tpl).await {
                                    state::toast(ToastKind::Err, e);
                                    return;
                                }
                            }
                            state::toast(ToastKind::Ok, tp("{n} modèle(s) importé(s).", &[("n", n.to_string())]));
                        }
                        Err(e) => state::toast(ToastKind::Err, tp("Import impossible : {e}", &[("e", msg(&e))])),
                    }
                }
                Some(Err(_)) => state::toast(ToastKind::Err, t("Fichier trop gros (2 Mo maximum).")),
                None => {}
            }
        });
    };
    let export_mine = move || {
        let mine = state::user_templates();
        if mine.is_empty() {
            state::toast(ToastKind::Info, t("Aucun modèle personnel à exporter."));
            return;
        }
        export(&mine, "kabel-modeles.json");
    };
    let card = move |tpl: Template| {
        let id = tpl.id.clone();
        let id2 = id.clone();
        let builtin = tpl.builtin == Some(true);
        let is_current = Signal::derive(move || a.settings.with(|s| s.current_id == id));
        let (disc, ic) = template_disc(&tpl);
        let name = tpl.name.clone();
        let t_use = tpl.clone();
        let t_edit = tpl.clone();
        let t_exp = tpl.clone();
        let u11 = crate::model::is_u11(&tpl.size);
        let zoom = if u11 { 0.34 } else { 0.7 };
        let ex = example_values(&tpl);
        let name_del = name.clone();
        let use_it = move |_| {
            state::select_template(&t_use.id);
            state::toast(ToastKind::Info, tp("Modèle « {nom} » sélectionné (vue Étiquette).", &[("nom", t_use.name.clone())]));
            state::go(Route::Label);
        };
        let edit_it = move |_| {
            if t_edit.builtin == Some(true) {
                let mut idgen = new_id;
                let c = clone_template(&t_edit, None, lang(), &mut idgen);
                edit(c, true);
            } else {
                edit(t_edit.clone(), false);
            }
        };
        view! {
            <article class="panel tpl" class:current=is_current>
                <div class="body">
                    <div class="t-head">
                        <span class=format!("disc {disc}")><svg class="ico" aria-hidden="true" inner_html=format!("<use href=\"#i-{ic}\"></use>")></svg></span>
                        <div>
                            <h3>{name.clone()}</h3>
                            <div class="badges">
                                <span class="badge">{size_badge(&tpl.size)}</span>
                                {if builtin { view! { <span class="badge">{t("Fourni")}</span> }.into_any() } else { view! { <span class="badge violet">{t("Personnel")}</span> }.into_any() }}
                                {move || is_current.get().then(|| view! { <span class="badge cyan">{t("En cours")}</span> })}
                            </div>
                        </div>
                    </div>
                    <div class="desc">{tpl.description.clone().unwrap_or_default()}</div>
                    <div class="mini-stage">{mini_label(tpl.clone(), ex, zoom)}</div>
                </div>
                <div class="foot">
                    {move || if is_current.get() {
                        view! { <button class="btn btn-primary btn-sm" disabled>{t("Utilisé")}</button> }.into_any()
                    } else {
                        let u = use_it.clone();
                        view! { <button class="btn btn-primary btn-sm" on:click=u>{t("Utiliser")}</button> }.into_any()
                    }}
                    <button class="btn btn-ghost btn-sm" on:click=edit_it>{if builtin { t("Copier et modifier") } else { t("Modifier") }}</button>
                    <span class="spacer"></span>
                    <button class="icon-btn" aria-label=tp("Exporter {nom}", &[("nom", name.clone())]) title=t("Exporter")
                        on:click=move |_| export(std::slice::from_ref(&t_exp), &format!("kabel-{}.json", safe_name(&t_exp.name)))>{icon("download")}</button>
                    {(!builtin).then(|| view! {
                        <button class="icon-btn danger" aria-label=tp("Supprimer {nom}", &[("nom", name_del.clone())]) title=t("Supprimer")
                            on:click=move |_| a.confirm.set(Some(Confirm::DeleteTemplate { id: id2.clone(), name: name_del.clone() }))>{icon("trash")}</button>
                    })}
                </div>
            </article>
        }
    };
    view! {
        <div class="page-head">
            <div>
                <h1 id="h-mod">{t("Modèles")}</h1>
                <div class="sub">{move || {
                    let (n, f, p) = counts();
                    tp("{n} modèles · {f} fournis, {p} personnel(s)", &[("n", n.to_string()), ("f", f.to_string()), ("p", p.to_string())])
                }}</div>
            </div>
            <div class="actions">
                <button class="btn btn-ghost" on:click=move |_| import()>{icon("upload")}{t("Importer JSON…")}</button>
                <button class="btn btn-ghost" on:click=move |_| export_mine()>{icon("download")}{t("Exporter mes modèles")}</button>
                <button class="btn btn-primary" on:click=move |_| edit(new_template(), true)>{icon("plus")}{t("Nouveau")}</button>
            </div>
        </div>
        <div class="tpl-grid">
            <For each=move || a.templates.get() key=|t| serde_json::to_string(t).unwrap_or_default() let:tpl>
                {card(tpl)}
            </For>
        </div>
    }
}
