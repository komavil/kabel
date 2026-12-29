// SPDX-License-Identifier: AGPL-3.0-or-later
//! Composants communs : icône du jeu SVG embarqué, aperçu d'étiquette (canvas), compteur de copies, progression.

use crate::canvas::{self, Marks};
use crate::i18n::t;
use crate::state::{app, Progress};
use kabel_core::render::Bitmap;
use kabel_core::types::*;
use leptos::html;
use leptos::prelude::*;

/// Icône du jeu de symboles (`<symbol id="i-…">` de `index.html`), trait 1,6, `currentColor`.
pub fn icon(name: &'static str) -> impl IntoView {
    view! { <svg class="ico" aria-hidden="true" inner_html=format!("<use href=\"#i-{name}\"></use>")></svg> }
}

pub fn icon_cls(name: &'static str, class: &'static str) -> impl IntoView {
    view! { <svg class=format!("ico {class}") aria-hidden="true" inner_html=format!("<use href=\"#i-{name}\"></use>")></svg> }
}

/// Aperçu d'une étiquette : image rendue par le cœur, échelle `zoom` (pixels par point), repères.
pub fn label_canvas(
    size: Signal<LabelSize>,
    image: Signal<Bitmap>,
    zoom: Signal<f64>,
    selection: Signal<Option<(f64, f64, f64, f64)>>,
    class: &'static str,
    node: NodeRef<html::Canvas>,
) -> impl IntoView {
    let a = app();
    Effect::new(move |_| {
        let s = size.get();
        let img = image.get();
        let z = zoom.get();
        let sel = selection.get();
        let head = a.printer.with(|p| p.head_px);
        if let Some(c) = node.get() {
            canvas::draw(&c, &s, &img, z, &Marks { head_px: head, selection: sel });
        }
    });
    let no_shadow = move || crate::model::is_u11(&size.get());
    view! { <canvas node_ref=node class=class class:no-shadow=no_shadow></canvas> }
}

/// Miniature d'étiquette (lot, modèles, historique) : rendue à la volée, échelle fixe.
pub fn mini_label(t: Template, v: Values, zoom: f64) -> impl IntoView {
    let r = kabel_core::render_label(&t, &v);
    let node = NodeRef::<html::Canvas>::new();
    let size = t.size;
    let img = r.image;
    Effect::new(move |_| {
        let head = app().printer.with(|p| p.head_px);
        if let Some(c) = node.get() {
            canvas::draw(&c, &size, &img, zoom, &Marks { head_px: head, selection: None });
        }
    });
    let u11 = crate::model::is_u11(&t.size);
    view! { <canvas node_ref=node class="lbl-cv thumb-cv" class:no-shadow=u11 aria-hidden="true"></canvas> }
}

/// Compteur de copies (− champ +), 1 à 99, borné à la sortie du champ.
pub fn stepper(value: Signal<u32>, set: impl Fn(u32) + Copy + Send + Sync + 'static, labelled_by: Option<&'static str>, narrow: bool) -> impl IntoView {
    let on_input = move |ev: leptos::ev::Event| {
        let v = event_target_value(&ev);
        if let Some(n) = crate::model::parse_num(&v) {
            set(crate::model::clamp_copies(n) as u32);
        }
    };
    let on_key = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "ArrowUp" => {
            ev.prevent_default();
            set((value.get_untracked() + 1).min(99));
        }
        "ArrowDown" => {
            ev.prevent_default();
            set(value.get_untracked().saturating_sub(1).max(1));
        }
        _ => {}
    };
    let node = NodeRef::<html::Input>::new();
    let on_blur = move |_| {
        if let Some(i) = node.get() {
            i.set_value(&value.get_untracked().to_string());
        }
    };
    view! {
        <div class="stepper" role="group" aria-labelledby=labelled_by aria-label=labelled_by.is_none().then(|| t("Copies"))>
            <button class="icon-btn" type="button" aria-label=t("Une copie de moins") title=t("Une copie de moins")
                on:click=move |_| set(value.get_untracked().saturating_sub(1).max(1))>{icon("minus")}</button>
            <input node_ref=node class="input" class:w44=narrow inputmode="numeric" aria-label=t("Copies (1 à 99)")
                prop:value=move || value.get().to_string() on:input=on_input on:keydown=on_key on:blur=on_blur/>
            <button class="icon-btn" type="button" aria-label=t("Une copie de plus") title=t("Une copie de plus")
                on:click=move |_| set((value.get_untracked() + 1).min(99))>{icon("plus")}</button>
        </div>
    }
}

/// Barre de progression d'impression (`.progress`).
pub fn progress_bar(p: Signal<Option<Progress>>) -> impl IntoView {
    move || {
        p.get().map(|p| {
            let pct = p.pct.min(100);
            view! {
                <div class="progress" role="status">
                    <div class="lbl"><span>{p.text.clone()}</span><b>{format!("{pct} %")}</b></div>
                    <div class="track" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow=pct.to_string()
                        aria-label=t("Progression de l'impression")><i style:width=format!("{pct}%")></i></div>
                </div>
            }
        })
    }
}

/// Groupe de boutons d'échelle × 1 … × max.
pub fn zoom_group(value: Signal<f64>, set: impl Fn(f64) + Copy + Send + Sync + 'static, max: u8, desk_max: u8) -> impl IntoView {
    let buttons = (1..=max)
        .map(|z| {
            let zf = f64::from(z);
            let title = (z == 1).then(|| t("Taille réelle"));
            let cls = if z > desk_max { "desk-only" } else { "" };
            view! {
                <button type="button" class=cls title=title aria-pressed=move || (value.get() == zf).to_string() on:click=move |_| set(zf)>
                    {format!("× {z}")}
                </button>
            }
        })
        .collect_view();
    view! { <div class="btn-group" role="group" aria-label=t("Échelle de l'aperçu")>{buttons}</div> }
}

/// État vide (`.vide`).
pub fn empty_state(ic: &'static str, title: String, text: String) -> impl IntoView {
    view! {
        <div class="vide">
            {icon(ic)}
            <b>{title}</b>
            <span>{text}</span>
        </div>
    }
}
