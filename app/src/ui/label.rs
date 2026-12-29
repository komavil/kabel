// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vue « Étiquette » (SPEC §6.1) : modèle, aperçu au point près, champs, encart « Incrémenter », impression.

use super::common::{icon, icon_cls, label_canvas, progress_bar, stepper, zoom_group};
use crate::canvas::{client_to_mm, display_to_label};
use crate::i18n::{msg, num, t, tp};
use crate::model::{fit_zoom, hit_field, next_token_value, series_preview, template_option};
use crate::printer;
use crate::state::{self, app, Batch, Link, Origin, Route, ToastKind};
use kabel_core::formats::label_px;
use kabel_core::series::{increment_rows, token_at, utf16_to_char_index, Token};
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

/// Encart d'incrémentation : champ, jeton sous le curseur, texte du champ.
#[derive(Clone, Debug, PartialEq)]
struct Inc {
    key: String,
    token: Token,
    text: String,
}

fn field_input(key: &str) -> Option<web_sys::HtmlInputElement> {
    crate::platform::document().get_element_by_id(&format!("fld-{key}")).and_then(|e| e.dyn_into().ok())
}

pub fn view() -> impl IntoView {
    let a = app();
    let tpl = Memo::new(move |_| state::current());
    let vals = Memo::new(move |_| state::values_for(&tpl.get()));
    let rendered = Memo::new(move |_| {
        let r = kabel_core::render_label(&tpl.get(), &vals.get());
        let w: Vec<String> = r.warnings.iter().map(msg).collect();
        (r.image, w)
    });
    let image = Signal::derive(move || rendered.with(|r| r.0.clone()));
    let size = Signal::derive(move || tpl.with(|t| t.size));

    // échelle : la plus grande qui tient dans la scène, sauf choix manuel (réglage « zoom »)
    let stage = NodeRef::<html::Div>::new();
    let stage_w = RwSignal::new(0.0f64);
    let measure = move || {
        // try_ : la vue a pu être détruite entre-temps (éditeur reconstruit pour un autre modèle)
        if let Some(Some(s)) = stage.try_get_untracked() {
            let w = f64::from(s.client_width()) - 32.0;
            if w > 0.0 {
                stage_w.try_set(w);
            }
        }
    };
    let resize = window_event_listener(leptos::ev::resize, move |_| measure());
    on_cleanup(move || resize.remove());
    Effect::new(move |_| {
        if a.route.get() == Route::Label {
            request_animation_frame(measure);
        }
    });
    let zoom = Signal::derive(move || {
        let mobile = a.mobile.get();
        let max = if mobile { 3 } else { 4 };
        let s = a.settings.get();
        if s.zoom_manual {
            s.zoom.min(f64::from(max))
        } else {
            let (w, _) = label_px(&size.get());
            let avail = stage_w.get();
            if avail <= 0.0 {
                1.0
            } else {
                f64::from(fit_zoom(w, avail, max))
            }
        }
    });
    let set_zoom = move |z: f64| {
        a.settings.update(|s| {
            s.zoom = z;
            s.zoom_manual = true;
        });
        state::save_settings();
    };

    // encart d'incrémentation
    let inc: RwSignal<Option<Inc>> = RwSignal::new(None);
    let inc_to = RwSignal::new(String::new());
    let copies = Signal::derive(move || a.settings.with(|s| s.copies()));
    let set_copies = move |n: u32| {
        a.settings.update(|s| s.copies = f64::from(n));
        state::save_settings();
    };
    let inc_rows = Memo::new(move |_| {
        inc.get().map(|i| increment_rows(&vals.get(), &i.key, &i.token, &inc_to.get()).map_err(|e| msg(&e)))
    });
    let check_caret = move |key: String| {
        let Some(input) = field_input(&key) else { return };
        let text = input.value();
        let pos = input.selection_start().ok().flatten().map(|p| p as usize).unwrap_or(text.encode_utf16().count());
        match token_at(&text, utf16_to_char_index(&text, pos)) {
            None => {
                if inc.with_untracked(|i| i.as_ref().is_some_and(|i| i.key == key)) {
                    inc.set(None);
                }
            }
            Some(tok) => {
                let same = inc.with_untracked(|i| i.as_ref().is_some_and(|i| i.key == key && i.token.start == tok.start && i.token.value == tok.value));
                if !same {
                    inc_to.set(next_token_value(&tok));
                }
                inc.set(Some(Inc { key, token: tok, text }));
            }
        }
    };
    // un autre modèle ferme l'encart
    Effect::new(move |_| {
        tpl.track();
        inc.set(None);
    });

    let busy = Signal::derive(move || a.progress.with(Option::is_some));
    let connected = Signal::derive(move || a.printer.with(|p| p.connected()));
    let no_bt = Signal::derive(move || a.printer.with(|p| p.link == Link::NoBluetooth));

    let print_one = move || {
        if busy.get_untracked() {
            state::toast(ToastKind::Err, t("Impression déjà en cours."));
            return;
        }
        let t = tpl.get_untracked();
        let v = vals.get_untracked();
        spawn_local(async move {
            printer::print_rows(t, vec![v], copies.get_untracked(), Origin::Label).await;
        });
    };
    let print_series = move || {
        let Some(Ok(rows)) = inc_rows.get_untracked() else { return };
        if busy.get_untracked() {
            state::toast(ToastKind::Err, t("Impression déjà en cours."));
            return;
        }
        let t = tpl.get_untracked();
        spawn_local(async move {
            printer::print_rows(t, rows, copies.get_untracked(), Origin::Increment).await;
        });
    };
    let series_to_batch = move || {
        let Some(Ok(rows)) = inc_rows.get_untracked() else { return };
        a.batch.set(Batch { template_id: tpl.get_untracked().id, rows });
        inc.set(None);
        state::go(Route::Batch);
    };
    let add_to_batch = move || {
        let t = tpl.get_untracked();
        let v = vals.get_untracked();
        a.batch.update(|b| {
            if b.template_id != t.id {
                *b = Batch { template_id: t.id.clone(), rows: Vec::new() };
            }
            b.rows.push(v);
        });
        let n = a.batch.with_untracked(|b| b.rows.len());
        state::toast(ToastKind::Ok, tp("Ajoutée au lot ({n} étiquette(s)).", &[("n", n.to_string())]));
    };
    let png = move || {
        let t = tpl.get_untracked();
        let head = a.printer.with_untracked(|p| p.head_px);
        let (_, page, _) = printer::page_image(&t, &vals.get_untracked(), head);
        crate::canvas::download_png(&page, format!("{}-{}x{}.png", t.name, num(t.size.width_mm), num(t.size.length_mm)));
    };

    // Ctrl+P = Imprimer (bureau), y compris dans la WebView2 (impression système interceptée)
    let _keys = window_event_listener(leptos::ev::keydown, move |e| {
        if a.route.get_untracked() != Route::Label {
            return;
        }
        if (e.ctrl_key() || e.meta_key()) && e.key().eq_ignore_ascii_case("p") {
            e.prevent_default();
            if connected.get_untracked() {
                print_one();
            } else {
                state::toast(ToastKind::Err, t("Connecter d'abord l'imprimante (bouton « Connecter » en haut)."));
            }
        }
        if e.key() == "Escape" && inc.with_untracked(Option::is_some) {
            inc.set(None);
        }
    });

    // toucher l'aperçu : aller au champ
    let canvas = NodeRef::<html::Canvas>::new();
    let on_preview = move |ev: leptos::ev::MouseEvent| {
        let Some(c) = canvas.get_untracked() else { return };
        let (x, y) = client_to_mm(&c, ev.client_x(), ev.client_y(), zoom.get_untracked());
        let t = tpl.get_untracked();
        let Some((lx, ly)) = display_to_label(&t.size, x, y) else { return };
        if let Some(key) = hit_field(&t, lx, ly) {
            if let Some(i) = field_input(&key) {
                let _ = i.focus();
                let n = i.value().encode_utf16().count() as u32;
                let _ = i.set_selection_range(n, n);
                check_caret(key);
            }
        }
    };
    let aria_preview = move || {
        let v = vals.get();
        let parts: Vec<String> = tpl.with(|t| t.fields.iter().filter_map(|f| v.get(&f.key).filter(|x| !x.is_empty()).cloned()).collect());
        tp("Aperçu de l'étiquette : {liste}", &[("liste", parts.join(", "))])
    };
    let size_info = move || {
        let s = size.get();
        let (pw, ph) = label_px(&s);
        tp("{l} × {L} mm · {pl} × {pw} points", &[("l", num(s.length_mm)), ("L", num(s.width_mm)), ("pl", pw.to_string()), ("pw", ph.to_string())])
    };

    let tpl_select = move |id: &'static str| {
        let on_change = move |ev: leptos::ev::Event| state::select_template(&event_target_value(&ev));
        view! {
            <select id=id class="input" on:change=on_change>
                <For each=move || a.templates.get() key=|t| (t.id.clone(), t.name.clone(), t.size.width_mm.to_bits(), t.size.length_mm.to_bits()) let:t>
                    {
                        let id2 = t.id.clone();
                        view! { <option value=t.id.clone() selected=move || a.settings.with(|s| s.current_id == id2)>{template_option(&t)}</option> }
                    }
                </For>
            </select>
        }
    };

    let encart = move || {
        inc.get().map(|i| {
            let title = tp("Incrémenter « {jeton} » de {texte}", &[("jeton", i.token.value.clone()), ("texte", i.text.clone())]);
            let serie = move || match inc_rows.get() {
                Some(Ok(rows)) => {
                    let key = inc.with(|x| x.as_ref().map(|x| x.key.clone())).unwrap_or_default();
                    let list: Vec<String> = rows.iter().map(|r| r.get(&key).cloned().unwrap_or_default()).collect();
                    view! { <div class="serie"><span class="n">{state::n_labels(rows.len())}</span>{series_preview(&list)}</div> }.into_any()
                }
                Some(Err(e)) => view! { <div class="serie err">{e}</div> }.into_any(),
                None => ().into_any(),
            };
            let invalid = move || !matches!(inc_rows.get(), Some(Ok(_)));
            let n_print = move || match inc_rows.get() {
                Some(Ok(rows)) => rows.len() as u32 * copies.get(),
                _ => 0,
            };
            view! {
                <div class="inc" role="group" aria-labelledby="inc-t">
                    <div class="inc-head">
                        {icon_cls("hash", "ico-cyan")}
                        <h3 id="inc-t">{title}</h3>
                        <button class="icon-btn bare" aria-label=t("Fermer") title=t("Fermer (Échap)") on:click=move |_| inc.set(None)>{icon("x")}</button>
                    </div>
                    <div class="row">
                        <div class="form-row">
                            <label for="inc-to">{t("Jusqu'à")}</label>
                            <input id="inc-to" class="input mono" autocomplete="off" spellcheck="false" prop:value=move || inc_to.get()
                                on:input=move |ev| inc_to.set(event_target_value(&ev))
                                on:keydown=move |e: leptos::ev::KeyboardEvent| {
                                    if e.key() == "Enter" { e.prevent_default(); if connected.get_untracked() { print_series() } }
                                    if e.key() == "Escape" { inc.set(None) }
                                }/>
                        </div>
                        {serie}
                    </div>
                    <div class="form-actions">
                        <button class="btn btn-outline" disabled=invalid on:click=move |_| series_to_batch()>{icon("batch")}{t("Voir dans Lot")}</button>
                        <button class="btn btn-primary" disabled=move || invalid() || busy.get() || !connected.get() on:click=move |_| print_series()>
                            {icon("printer")}{move || tp("Imprimer {n} étiquettes", &[("n", n_print().to_string())])}
                        </button>
                    </div>
                </div>
            }
        })
    };

    let fields = move || {
        let t = tpl.get();
        if t.fields.is_empty() {
            return view! { <p class="muted">{crate::i18n::t("Ce modèle n'a pas de champ variable.")}</p> }.into_any();
        }
        let tid = t.id.clone();
        t.fields
            .iter()
            .map(|f| {
                let key = f.key.clone();
                let k1 = key.clone();
                let k2 = key.clone();
                let k3 = key.clone();
                let k4 = key.clone();
                let tid = tid.clone();
                let ex = f.example.clone().filter(|x| !x.is_empty());
                let focus = move || inc.with(|i| i.as_ref().is_some_and(|i| i.key == k3));
                let value = move || vals.with(|v| v.get(&k1).cloned().unwrap_or_default());
                let later = move || {
                    let k = k2.clone();
                    set_timeout(move || check_caret(k), std::time::Duration::from_millis(0));
                };
                let l1 = later.clone();
                let l2 = later.clone();
                let l3 = later.clone();
                view! {
                    <div class="form-row field" class:focus=focus>
                        <label for=format!("fld-{key}")>{f.label.clone()}</label>
                        <input id=format!("fld-{key}") class="input" autocomplete="off" spellcheck="false" prop:value=value
                            on:input=move |ev| {
                                state::set_value(&tid, &key, event_target_value(&ev));
                                check_caret(key.clone());
                            }
                            on:click=move |_| l1() on:keyup=move |_| l2() on:focus=move |_| l3() on:select=move |_| later()
                            on:keydown=|e: leptos::ev::KeyboardEvent| if e.key() == "Enter" { e.prevent_default() }/>
                        {ex.map(|x| view! { <span class="aide">{tp("ex. {x}", &[("x", x)])}</span> })}
                    </div>
                    {move || inc.with(|i| i.as_ref().is_some_and(|i| i.key == k4)).then(encart)}
                }
            })
            .collect_view()
            .into_any()
    };

    let print_status = move || {
        if connected.get() {
            let p = a.printer.get();
            view! { <span class="st ok">{tp("{m} · densité {d}", &[("m", p.label()), ("d", state::density_tracked().to_string())])}</span> }.into_any()
        } else {
            view! { <span class="st">{t("Non connectée")}</span> }.into_any()
        }
    };
    let print_button_desk = move || {
        if busy.get() {
            view! { <button class="btn btn-primary btn-lg btn-block" disabled>{icon_cls("spinner", "spin")}{t("Impression…")}</button> }.into_any()
        } else if no_bt.get() {
            view! { <button class="btn btn-primary btn-lg btn-block" disabled title=t("Web Bluetooth absent")>{icon("printer")}{t("Imprimer")}</button> }.into_any()
        } else if !connected.get() {
            view! { <button class="btn btn-outline btn-lg btn-block" on:click=|_| printer::connect_clicked()>{icon("bt")}{t("Connecter l'imprimante")}</button> }.into_any()
        } else {
            view! { <button class="btn btn-primary btn-lg btn-block" on:click=move |_| print_one()>{icon("printer")}{t("Imprimer")}</button> }.into_any()
        }
    };
    let print_button_mob = move || {
        if busy.get() {
            view! { <button class="btn btn-primary" disabled>{icon_cls("spinner", "spin")}{t("Impression…")}</button> }.into_any()
        } else if no_bt.get() {
            view! { <button class="btn btn-primary" disabled>{t("Imprimer")}</button> }.into_any()
        } else if !connected.get() {
            view! { <button class="btn btn-primary" on:click=|_| printer::connect_clicked()>{icon("bt")}{t("Connecter")}</button> }.into_any()
        } else {
            view! { <button class="btn btn-primary" on:click=move |_| print_one()>{icon("printer")}{t("Imprimer")}</button> }.into_any()
        }
    };
    let progress = Signal::derive(move || a.progress.get().filter(|p| matches!(p.origin, Origin::Label | Origin::Increment)));
    let warnings = move || {
        rendered.with(|r| r.1.clone()).into_iter().map(|w| view! { <div class="note warn">{format!("⚠ {w}")}</div> }).collect_view()
    };

    view! {
        <div class="page-head desk-only">
            <div>
                <h1 id="h-etiq">{t("Étiquette")}</h1>
                <div class="sub">{t("Remplir les champs, vérifier l'aperçu, imprimer.")}</div>
            </div>
        </div>
        <h1 class="sr mob-only">{t("Étiquette")}</h1>
        <div class="fiche">
            <div class="stack">
                <div class="panel mob-only">
                    <div class="body pad-sm">
                        <div class="form-row"><label for="tpl-m">{t("Modèle")}</label>{tpl_select("tpl-m")}</div>
                    </div>
                </div>
                <div class="panel">
                    <div class="head">
                        {icon("label")}<h2>{t("Aperçu")}</h2>
                        <div class="right">
                            <span class="desk-only">{size_info}</span>
                            {zoom_group(zoom, set_zoom, 4, 3)}
                        </div>
                    </div>
                    <div class="body">
                        <div class="stage" node_ref=stage>
                            <div class="lbl-wrap" role="img" aria-label=aria_preview on:click=on_preview>
                                {label_canvas(size, image, zoom, Signal::derive(|| None), "lbl-cv", canvas)}
                            </div>
                            <div class="cap">{t("Toucher un texte de l'aperçu pour aller à son champ")}<span class="mob-only">{move || format!(" · {} × {} mm", num(size.get().length_mm), num(size.get().width_mm))}</span></div>
                        </div>
                        <div class="stack g6 mt10">{warnings}</div>
                    </div>
                </div>
                <div class="panel">
                    <div class="head">
                        {icon("edit")}<h2>{t("Champs")}</h2>
                        <div class="right desk-only">{t("Curseur sur un chiffre ou une lettre seule = incrémenter")}</div>
                    </div>
                    <div class="body"><div class="fields">{fields}</div></div>
                </div>
            </div>
            <div class="aside-sticky desk-only">
                <div class="panel">
                    <div class="head">{icon("tpl")}<h2>{t("Modèle")}</h2><div class="right"><a href="#/modeles">{t("Tous les modèles")}</a></div></div>
                    <div class="body stack g12">
                        <div class="form-row"><label for="tpl-d">{t("Modèle")}</label>{tpl_select("tpl-d")}</div>
                        <div class="muted">{move || tpl.with(|t| t.description.clone().unwrap_or_default())}</div>
                    </div>
                </div>
                <div class="panel">
                    <div class="head">{icon("printer")}<h2>{t("Impression")}</h2><div class="right">{print_status}</div></div>
                    <div class="body stack g14">
                        <div class="form-row">
                            <span class="lbl" id="cp-l">{t("Copies")}</span>
                            {stepper(copies, set_copies, Some("cp-l"), false)}
                        </div>
                        {print_button_desk}
                        {progress_bar(progress)}
                        <div class="form-actions">
                            <button class="btn btn-ghost flex1" on:click=move |_| add_to_batch()>{icon("batch")}{t("Ajouter au lot")}</button>
                            <button class="btn btn-ghost" title=t("Télécharger l'image exacte envoyée à l'imprimante") on:click=move |_| png()>{icon("download")}"PNG"</button>
                        </div>
                    </div>
                </div>
            </div>
        </div>
        <div class="mob-only">{progress_bar(progress)}</div>
        <div class="actionbar">
            {stepper(copies, set_copies, None, true)}
            <button class="icon-btn" aria-label=t("Ajouter au lot") title=t("Ajouter au lot") on:click=move |_| add_to_batch()>{icon("batch")}</button>
            <button class="icon-btn" aria-label=t("Télécharger le PNG") title="PNG" on:click=move |_| png()>{icon("download")}</button>
            {print_button_mob}
        </div>
    }
}
