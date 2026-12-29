// SPDX-License-Identifier: AGPL-3.0-or-later
//! Éditeur de modèle (SPEC §6.4, §7) : nom, format (dont U11), aperçu modifiable (glisser, flèches), éléments,
//! propriétés, champs, enregistrer / fermer.

use super::common::{icon, icon_cls, label_canvas, zoom_group};
use crate::canvas::{client_to_mm, display_to_label};
use crate::i18n::{lang, msg, num, t, tp};
use crate::model::{
    bbox, clamp_to_face, element_summary, fit_zoom, hit_element, is_u11, move_by, new_element, num_prop, parse_num, placements, preset_id,
    set_prop, size_summary, type_icon, type_label, with_id, with_zone, ELEMENT_TYPES,
};
use crate::platform::new_id;
use crate::state::{self, app, Confirm, Editing, Route, ToastKind};
use kabel_core::fields::{example_values, sync_fields};
use kabel_core::formats::{edit_area, flag_parts, format_size, formats, label_px, validate_size, U11};
use kabel_core::icons::{icon_key, icon_label, ICON_NAMES};
use kabel_core::types::*;
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{json, Value};

/// Glisser en cours : (élément, x et y de départ en mm, élément sur la face miroir, déplacé).
type Drag = (usize, f64, f64, bool, bool);

/// Modifie le modèle en cours d'édition (marque « modifié », réaligne les champs sur les `{{…}}`).
fn edit(f: impl FnOnce(&mut Editing)) {
    app().editing.update(|e| {
        if let Some(e) = e.as_mut() {
            f(e);
            e.tpl = sync_fields(e.tpl.clone());
            e.dirty = true;
        }
    });
}

fn edit_el(idx: usize, f: impl FnOnce(&LabelElement) -> LabelElement) {
    edit(|e| {
        if let Some(el) = e.tpl.elements.get(idx) {
            let mut n = f(el);
            if is_u11(&e.tpl.size) {
                let p = flag_parts(&e.tpl.size);
                n = clamp_to_face(&n, p.face_mm, e.tpl.size.width_mm).0;
            }
            e.tpl.elements[idx] = n;
        }
    });
}

fn short_id() -> String {
    new_id().chars().take(8).collect()
}

/// Enregistre (Ctrl+S ou bouton).
fn save() {
    let a = app();
    let Some(e) = a.editing.get_untracked() else { return };
    let name = e.tpl.name.trim().to_string();
    if name.is_empty() {
        a.editing.update(|x| {
            if let Some(x) = x.as_mut() {
                x.name_error = true;
            }
        });
        state::toast(ToastKind::Err, t("Nom de modèle requis."));
        return;
    }
    let mut final_t = sync_fields(e.tpl.clone());
    final_t.name = name.clone();
    final_t.builtin = None;
    spawn_local(async move {
        match state::save_template(final_t.clone()).await {
            Ok(()) => {
                app().editing.update(|x| {
                    if let Some(x) = x.as_mut() {
                        x.tpl = final_t;
                        x.dirty = false;
                        x.is_new = false;
                        x.name_error = false;
                    }
                });
                state::toast(ToastKind::Ok, tp("Modèle « {nom} » enregistré.", &[("nom", name)]));
            }
            Err(e) => state::toast(ToastKind::Err, e),
        }
    });
}

fn close() {
    let a = app();
    if a.editing.with_untracked(|e| e.as_ref().is_some_and(|e| e.dirty)) {
        a.confirm.set(Some(Confirm::CloseEditor));
    } else {
        a.editing.set(None);
        state::go(Route::Templates);
    }
}

pub fn view() -> impl IntoView {
    let a = app();
    // pas de modèle en édition (page rechargée sur #/editeur) : retour à la liste
    Effect::new(move |_| {
        if a.route.get() == Route::Editor && a.ready.get() && a.editing.with(Option::is_none) {
            state::go(Route::Templates);
        }
    });
    let _keys = window_event_listener(leptos::ev::keydown, move |e| {
        if a.route.get_untracked() != Route::Editor {
            return;
        }
        if (e.ctrl_key() || e.meta_key()) && e.key().eq_ignore_ascii_case("s") {
            e.prevent_default();
            save();
        }
    });
    move || {
        // l'éditeur est reconstruit à chaque ouverture d'un modèle (identifiant), pas à chaque modification
        let id = a.editing.with(|e| e.as_ref().map(|e| e.tpl.id.clone()));
        id.map(|_| untrack(editor_body))
    }
}

fn editor_body() -> impl IntoView {
    let a = app();
    let ed = a.editing;
    let tpl = Memo::new(move |_| ed.with(|e| e.as_ref().map(|e| e.tpl.clone())).unwrap_or_else(state::current_untracked));
    let size = Signal::derive(move || tpl.with(|t| t.size));
    let zone = Signal::derive(move || ed.with(|e| e.as_ref().map(|e| e.zone).unwrap_or(Zone::Face)));
    let selected = Signal::derive(move || ed.with(|e| e.as_ref().and_then(|e| e.selected)));
    let dirty = Signal::derive(move || ed.with(|e| e.as_ref().is_some_and(|e| e.dirty)));
    let is_new = ed.with_untracked(|e| e.as_ref().is_some_and(|e| e.is_new));
    let rendered = Memo::new(move |_| {
        let t = tpl.get();
        let r = kabel_core::render_label(&t, &example_values(&t));
        (r.image, r.warnings.iter().map(msg).collect::<Vec<_>>())
    });
    let image = Signal::derive(move || rendered.with(|r| r.0.clone()));
    let in_zone = move |t: &Template, el: &LabelElement| t.size.kind != SizeKind::Flag || el.zone().unwrap_or(Zone::Face).editing() == zone.get_untracked();

    // échelle : × 1 à × 3, la plus grande qui tient, sauf choix manuel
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
    request_animation_frame(measure);
    Effect::new(move |_| {
        if a.route.get() == Route::Editor {
            request_animation_frame(measure);
        }
    });
    let zoom = Signal::derive(move || {
        if let Some(z) = a.settings.with(|s| s.zoom_editor) {
            return z.clamp(1.0, 3.0);
        }
        let (w, _) = label_px(&size.get());
        let avail = stage_w.get();
        if avail <= 0.0 {
            1.0
        } else {
            f64::from(fit_zoom(w, avail, 3))
        }
    });
    let set_zoom = move |z: f64| {
        a.settings.update(|s| s.zoom_editor = Some(z));
        state::save_settings();
    };

    // sélection dessinée : boîte de l'élément à sa place de conception
    let selection = Signal::derive(move || {
        let t = tpl.get();
        let i = selected.get()?;
        let el = t.elements.get(i)?;
        let z = el.zone().unwrap_or(Zone::Face);
        let p = *placements(&t.size, z).first()?;
        let (x, y, w, h) = bbox(el);
        Some((p.ox + x, y, w, h))
    });

    // glisser au doigt / à la souris
    let canvas = NodeRef::<html::Canvas>::new();
    let drag: StoredValue<Option<Drag>> = StoredValue::new(None);
    let to_label = move |ev: &leptos::ev::PointerEvent| -> Option<(f64, f64)> {
        let c = canvas.get_untracked()?;
        let (x, y) = client_to_mm(&c, ev.client_x(), ev.client_y(), zoom.get_untracked());
        display_to_label(&size.get_untracked(), x, y)
    };
    let on_down = move |ev: leptos::ev::PointerEvent| {
        let Some((x, y)) = to_label(&ev) else { return };
        let t = tpl.get_untracked();
        let z = zone.get_untracked();
        let only = (t.size.kind == SizeKind::Flag).then_some(z);
        let Some((i, mirrored)) = hit_element(&t, x, y, only, 0.5, |el| in_zone(&t, el)) else { return };
        ed.update(|e| {
            if let Some(e) = e.as_mut() {
                e.selected = Some(i);
            }
        });
        drag.set_value(Some((i, x, y, mirrored, false)));
        if let Some(c) = canvas.get_untracked() {
            let _ = c.set_pointer_capture(ev.pointer_id());
        }
        ev.prevent_default();
    };
    let on_move = move |ev: leptos::ev::PointerEvent| {
        let Some((i, sx, sy, mirrored, clamped)) = drag.get_value() else { return };
        let Some((x, y)) = to_label(&ev).or_else(|| {
            let c = canvas.get_untracked()?;
            Some(client_to_mm(&c, ev.client_x(), ev.client_y(), zoom.get_untracked()))
        }) else {
            return;
        };
        let dx = ((x - sx) * 10.0).round() / 10.0;
        let dy = ((y - sy) * 10.0).round() / 10.0;
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let dxx = if mirrored { -dx } else { dx };
        let mut hit_edge = clamped;
        edit(|e| {
            if let Some(el) = e.tpl.elements.get(i) {
                let mut n = move_by(el, dxx, dy);
                if is_u11(&e.tpl.size) {
                    let p = flag_parts(&e.tpl.size);
                    let (c, ch) = clamp_to_face(&n, p.face_mm, e.tpl.size.width_mm);
                    n = c;
                    hit_edge |= ch;
                }
                e.tpl.elements[i] = n;
            }
        });
        drag.set_value(Some((i, sx + dx, sy + dy, mirrored, hit_edge)));
    };
    let on_up = move |_| {
        if let Some((_, _, _, _, clamped)) = drag.get_value() {
            if clamped && is_u11(&size.get_untracked()) {
                state::toast(ToastKind::Info, t("La queue n'est pas imprimable : élément ramené sur la face."));
            }
        }
        drag.set_value(None);
    };
    let delete_selected = move || {
        let Some(i) = selected.get_untracked() else { return };
        edit(|e| {
            if i < e.tpl.elements.len() {
                e.tpl.elements.remove(i);
            }
            e.selected = None;
        });
    };
    let on_scene_key = move |ev: leptos::ev::KeyboardEvent| {
        let Some(i) = selected.get_untracked() else { return };
        let step = if ev.shift_key() { 1.0 } else { 0.25 };
        let (dx, dy) = match ev.key().as_str() {
            "ArrowLeft" => (-step, 0.0),
            "ArrowRight" => (step, 0.0),
            "ArrowUp" => (0.0, -step),
            "ArrowDown" => (0.0, step),
            "Delete" => {
                ev.prevent_default();
                delete_selected();
                return;
            }
            _ => return,
        };
        ev.prevent_default();
        let before = tpl.with_untracked(|t| t.elements.get(i).cloned());
        edit_el(i, |el| move_by(el, dx, dy));
        let after = tpl.with_untracked(|t| t.elements.get(i).cloned());
        if is_u11(&size.get_untracked()) && before.is_some() && after == before {
            state::toast(ToastKind::Info, t("La queue n'est pas imprimable : élément ramené sur la face."));
        }
    };
    let announce = move || {
        let t = tpl.get();
        selected.get().and_then(|i| t.elements.get(i).map(|el| element_summary(el, lang()))).map(|(a, b)| format!("{a} : {b}")).unwrap_or_default()
    };

    // format
    let open_fmt = is_new;
    let size_err: RwSignal<Option<(&'static str, String)>> = RwSignal::new(None);
    let set_size = move |s: LabelSize, field: &'static str| {
        if let Some(m) = validate_size(&s) {
            size_err.set(Some((field, msg(&m))));
            return;
        }
        size_err.set(None);
        edit(|e| {
            e.tpl.size = s;
            if e.tpl.size.kind != SizeKind::Flag || is_u11(&e.tpl.size) {
                e.zone = Zone::Face;
            }
        });
    };
    let on_preset = move |ev: leptos::ev::Event| {
        let id = event_target_value(&ev);
        if let Some(s) = format_size(&id) {
            set_size(s, "fmt");
        }
    };
    let num_size = move |field: &'static str, apply: fn(&mut LabelSize, f64)| {
        move |ev: leptos::ev::Event| {
            let Some(v) = parse_num(&event_target_value(&ev)) else {
                size_err.set(Some((field, t("Nombre attendu."))));
                return;
            };
            let mut s = size.get_untracked();
            apply(&mut s, v);
            set_size(s, field);
        }
    };
    let err_for = move |field: &'static str| move || size_err.get().filter(|(f, _)| *f == field).map(|(_, m)| view! { <span class="form-erreur">{m}</span> });

    let format_panel = move || {
        let s = size.get();
        let pid = preset_id(&s);
        let u11 = is_u11(&s);
        let flag = s.kind == SizeKind::Flag;
        let options = formats(lang())
            .into_iter()
            .filter(|f| f.id != "12.5x109" || pid == "12.5x109")
            .map(|f| {
                let label = if f.id == "u11" { t("U11 — câble drapeau 12,5 × 109 mm") } else { f.label.clone() };
                view! { <option value=f.id selected=pid == f.id>{label}</option> }
            })
            .collect_view();
        let mirror = s.flag_b_mirror != Some(false);
        let tail_first = s.tail_first == Some(true);
        view! {
            <div class="form-grid g3 g170">
                <div class="form-row"><label for="e-fmt">{t("Format")}</label>
                    <select id="e-fmt" class="input" on:change=on_preset>
                        {options}
                        <option value="custom" selected=pid == "custom">{t("Personnalisé")}</option>
                    </select>
                    {u11.then(|| view! { <span class="aide">{t("U11 : 2 faces de 37 mm + queue 35 × 7 mm")}</span> })}
                    {err_for("fmt")}
                </div>
                <div class="form-row"><label for="e-w">{t("Largeur rouleau (mm)")}</label>
                    <input id="e-w" class="input mono" inputmode="decimal" prop:value=num(s.width_mm) on:change=num_size("w", |s, v| s.width_mm = v)/>{err_for("w")}</div>
                <div class="form-row"><label for="e-l">{t("Longueur (mm)")}</label>
                    <input id="e-l" class="input mono" inputmode="decimal" prop:value=num(s.length_mm) on:change=num_size("l", |s, v| s.length_mm = v)/>{err_for("l")}</div>
                <div class="form-row"><label for="e-k">{t("Type")}</label>
                    <select id="e-k" class="input" on:change=move |ev| {
                        let mut s2 = size.get_untracked();
                        if event_target_value(&ev) == "flag" {
                            s2.kind = SizeKind::Flag;
                            s2.wrap_mm = Some(s2.wrap_mm.unwrap_or(35.0));
                            s2.flag_b_mirror = Some(s2.flag_b_mirror.unwrap_or(true));
                        } else {
                            s2 = LabelSize { width_mm: s2.width_mm, length_mm: s2.length_mm, kind: SizeKind::Rect, wrap_mm: None, flag_b_mirror: None, flag_layout: None, tail_first: None };
                        }
                        set_size(s2, "k");
                    }>
                        <option value="rect" selected=!flag>{t("Étiquette simple")}</option>
                        <option value="flag" selected=flag>{t("Câble drapeau")}</option>
                    </select>{err_for("k")}</div>
                {(flag && u11).then(|| view! {
                    <div class="form-row"><span class="lbl">{t("Queue (non imprimée)")}</span>
                        <input class="input mono" value="35 × 7 mm" readonly aria-label=t("Queue : 35 × 7 mm, fixée par le format U11")/>
                        <span class="aide">{t("fixée par le format U11")}</span></div>
                    <div class="form-row"><label for="e-z">{t("Éléments de")}</label>
                        <select id="e-z" class="input"><option>{t("Faces (face 2 = face 1 en miroir)")}</option></select></div>
                    <div class="form-row jend">
                        <label class="check fs13"><span class="switch">
                            <input type="checkbox" prop:checked=mirror on:change=move |ev| { let mut s2 = size.get_untracked(); s2.flag_b_mirror = Some(event_target_checked(&ev)); set_size(s2, "m"); }/>
                            <span class="slider"></span></span>{t("Face 2 en miroir")}</label>
                    </div>
                    <div class="form-row jend">
                        <label class="check fs13"><span class="switch">
                            <input type="checkbox" prop:checked=tail_first on:change=move |ev| { let mut s2 = size.get_untracked(); s2.tail_first = Some(event_target_checked(&ev)); set_size(s2, "q"); }/>
                            <span class="slider"></span></span>{t("Queue en premier")}</label>
                    </div>
                })}
                {(flag && !u11).then(|| view! {
                    <div class="form-row"><label for="e-wr">{t("Zone enroulée (mm)")}</label>
                        <input id="e-wr" class="input mono" inputmode="decimal" prop:value=num(s.wrap_mm.unwrap_or(35.0)) on:change=num_size("wr", |s, v| s.wrap_mm = Some(v))/>{err_for("wr")}</div>
                    <div class="form-row"><label for="e-z">{t("Éléments de")}</label>
                        <select id="e-z" class="input" on:change=move |ev| {
                            let z = if event_target_value(&ev) == "wrap" { Zone::Wrap } else { Zone::Face };
                            ed.update(|e| if let Some(e) = e.as_mut() { e.zone = z; e.selected = None; });
                        }>
                            <option value="face" selected=move || zone.get() == Zone::Face>{t("Drapeaux (A ; B en miroir)")}</option>
                            <option value="wrap" selected=move || zone.get() == Zone::Wrap>{t("Zone enroulée")}</option>
                        </select></div>
                    <div class="form-row jend">
                        <label class="check fs13"><span class="switch">
                            <input type="checkbox" prop:checked=mirror on:change=move |ev| { let mut s2 = size.get_untracked(); s2.flag_b_mirror = Some(event_target_checked(&ev)); set_size(s2, "m"); }/>
                            <span class="slider"></span></span>{t("Drapeau B en miroir (flèches opposées)")}</label>
                    </div>
                })}
                <div class="form-row wide"><label for="e-d">{t("Description")}</label>
                    <input id="e-d" class="input" prop:value=move || tpl.with(|t| t.description.clone().unwrap_or_default())
                        on:input=move |ev| { let v = event_target_value(&ev); edit(|e| e.tpl.description = (!v.is_empty()).then_some(v)); }/></div>
            </div>
        }
    };

    // éléments
    let add_type = RwSignal::new("text".to_string());
    let add = move || {
        let t0 = tpl.get_untracked();
        let z = zone.get_untracked();
        let (w, h) = edit_area(&t0.size, z);
        let mut el = new_element(&add_type.get_untracked(), w, h, short_id(), &t("texte"));
        if t0.size.kind == SizeKind::Flag {
            el = with_zone(&el, Some(z));
        }
        edit(|e| {
            e.tpl.elements.push(el);
            e.selected = Some(e.tpl.elements.len() - 1);
        });
    };
    let el_list = move || {
        let t0 = tpl.get();
        let sel = selected.get();
        t0.elements
            .iter()
            .enumerate()
            .filter(|(_, el)| in_zone(&t0, el))
            .map(|(i, el)| {
                let (ty, detail) = element_summary(el, lang());
                let active = sel == Some(i);
                let ic = type_icon(el.type_name());
                view! {
                    <button class="el-item" class:active=active role="option" aria-selected=active.to_string()
                        on:click=move |_| ed.update(|e| if let Some(e) = e.as_mut() { e.selected = Some(i) })>
                        <svg class="ico" aria-hidden="true" inner_html=format!("<use href=\"#i-{ic}\"></use>")></svg>
                        <span class="s">{ty}<small>{detail}</small></span>
                    </button>
                }
            })
            .collect_view()
    };
    let list_keys = move |ev: leptos::ev::KeyboardEvent| {
        let t0 = tpl.get_untracked();
        let idxs: Vec<usize> = t0.elements.iter().enumerate().filter(|(_, el)| in_zone(&t0, el)).map(|(i, _)| i).collect();
        let cur = selected.get_untracked().and_then(|s| idxs.iter().position(|x| *x == s));
        let next = match ev.key().as_str() {
            "ArrowDown" => Some(cur.map_or(0, |c| (c + 1).min(idxs.len().saturating_sub(1)))),
            "ArrowUp" => Some(cur.map_or(0, |c| c.saturating_sub(1))),
            "Delete" => {
                ev.prevent_default();
                delete_selected();
                return;
            }
            _ => None,
        };
        if let Some(n) = next {
            ev.prevent_default();
            if let Some(i) = idxs.get(n) {
                let i = *i;
                ed.update(|e| if let Some(e) = e.as_mut() { e.selected = Some(i) });
            }
        }
    };

    // propriétés
    let reorder = move |delta: isize| {
        let Some(i) = selected.get_untracked() else { return };
        let n = tpl.with_untracked(|t| t.elements.len());
        let j = i as isize + delta;
        if j < 0 || j as usize >= n {
            return;
        }
        edit(|e| {
            e.tpl.elements.swap(i, j as usize);
            e.selected = Some(j as usize);
        });
    };
    let duplicate = move || {
        let Some(i) = selected.get_untracked() else { return };
        edit(|e| {
            if let Some(el) = e.tpl.elements.get(i) {
                let c = move_by(&with_id(el, short_id()), 1.0, 0.0);
                e.tpl.elements.push(c);
                e.selected = Some(e.tpl.elements.len() - 1);
            }
        });
    };
    let props = move || {
        // reconstruit seulement quand l'élément sélectionné (ou son type) change
        let key = selected.get().and_then(|i| tpl.with_untracked(|t| t.elements.get(i).map(|el| (i, el.type_name()))));
        untrack(move || props_panel(key, tpl, reorder, duplicate, delete_selected))
    };

    // champs
    let fields_table = move || {
        let keys: Vec<String> = tpl.with(|t| t.fields.iter().map(|f| f.key.clone()).collect());
        untrack(move || {
            if keys.is_empty() {
                return view! { <div class="body muted">{t("Aucun champ : écrire {{nom}} dans un texte, un QR ou un code-barres.")}</div> }.into_any();
            }
            let rows = keys
                .into_iter()
                .map(|k| {
                    let k1 = k.clone();
                    let k2 = k.clone();
                    let k3 = k.clone();
                    let k4 = k.clone();
                    let label = move || tpl.with(|t| t.fields.iter().find(|f| f.key == k1).map(|f| f.label.clone()).unwrap_or_default());
                    let example = move || tpl.with(|t| t.fields.iter().find(|f| f.key == k2).and_then(|f| f.example.clone()).unwrap_or_default());
                    view! {
                        <tr>
                            <td><code>{format!("{{{{{k}}}}}")}</code></td>
                            <td><input class="input" aria-label=tp("Libellé de {cle}", &[("cle", k.clone())]) prop:value=label
                                on:input=move |ev| { let v = event_target_value(&ev); let k = k3.clone(); edit(move |e| if let Some(f) = e.tpl.fields.iter_mut().find(|f| f.key == k) { f.label = if v.is_empty() { k.clone() } else { v } }); }/></td>
                            <td><input class="input mono" aria-label=tp("Exemple de {cle}", &[("cle", k.clone())]) prop:value=example
                                on:input=move |ev| { let v = event_target_value(&ev); let k = k4.clone(); edit(move |e| if let Some(f) = e.tpl.fields.iter_mut().find(|f| f.key == k) { f.example = Some(v) }); }/></td>
                        </tr>
                    }
                })
                .collect_view();
            view! {
                <div class="body flush"><div class="table-wrap"><table class="tbl">
                    <thead><tr><th>{t("Variable")}</th><th>{t("Libellé")}</th><th>{t("Exemple")}</th></tr></thead>
                    <tbody>{rows}</tbody>
                </table></div></div>
            }
            .into_any()
        })
    };

    let name_error = Signal::derive(move || ed.with(|e| e.as_ref().is_some_and(|e| e.name_error)));
    let caption = move || {
        let s = size.get();
        if is_u11(&s) {
            Some(if s.tail_first == Some(true) { t("Sortie de l'imprimante → queue, face 1, face 2") } else { t("Sortie de l'imprimante → face 1, face 2, queue") })
        } else {
            None
        }
    };
    let warnings = move || rendered.with(|r| r.1.clone()).into_iter().map(|w| view! { <div class="note warn">{format!("⚠ {w}")}</div> }).collect_view();
    let count = move || {
        let t0 = tpl.get();
        let n = t0.elements.iter().filter(|el| in_zone(&t0, el)).count();
        let z = if t0.size.kind != SizeKind::Flag {
            t("étiquette")
        } else if is_u11(&t0.size) {
            t("faces")
        } else if zone.get() == Zone::Wrap {
            t("zone enroulée")
        } else {
            t("drapeaux")
        };
        format!("{n} · {z}")
    };

    view! {
        <div class="breadcrumb"><a href="#/modeles" on:click=move |e| { e.prevent_default(); close() }>{t("Modèles")}</a><span class="chev">"›"</span>{move || tpl.with(|t| t.name.clone())}</div>
        <div class="page-head">
            <div class="name-row">
                <h1 id="h-ed" class="sr">{t("Éditeur de modèle")}</h1>
                <div class="form-row name-field">
                    <input class="input big" class:err=name_error aria-label=t("Nom du modèle") prop:value=move || tpl.with(|t| t.name.clone())
                        on:input=move |ev| { let v = event_target_value(&ev); edit(|e| { e.tpl.name = v; e.name_error = false; }); }/>
                    {move || name_error.get().then(|| view! { <span class="form-erreur">{t("Nom de modèle requis.")}</span> })}
                </div>
                {move || dirty.get().then(|| view! { <span class="dirty">{t("Modifications non enregistrées")}</span> })}
            </div>
            <div class="actions desk-only">
                <button class="btn btn-ghost" on:click=move |_| close()>{t("Fermer")}</button>
                <button class="btn btn-primary" on:click=move |_| save()>{icon("check")}{t("Enregistrer")}</button>
            </div>
        </div>
        <div class="stack">
            <details class="panel fmt" open=open_fmt>
                <summary class="head">{icon("tpl")}<h2>{t("Format")}</h2>
                    <div class="right"><span>{move || size_summary(&size.get())}</span><span class="link-like">{t("Modifier")}</span>{icon_cls("down", "ico-sm chev")}</div>
                </summary>
                <div class="body">{format_panel}</div>
            </details>
            <div class="panel">
                <div class="head">{icon("edit")}<h2>{t("Aperçu modifiable")}</h2>
                    <div class="right">{zoom_group(zoom, set_zoom, 3, 3)}</div>
                </div>
                <div class="body stack g10">
                    <div class="stage edit" node_ref=stage>
                        <div class="lbl-wrap" tabindex="0" role="img" aria-label=t("Aperçu modifiable")
                            on:pointerdown=on_down on:pointermove=on_move on:pointerup=on_up on:pointercancel=on_up on:keydown=on_scene_key>
                            {label_canvas(size, image, zoom, selection, "lbl-cv", canvas)}
                        </div>
                        {move || tpl.with(|t| t.elements.is_empty()).then(|| view! { <div class="cap">{t("Modèle vide : ajouter des éléments.")}</div> })}
                        {move || caption().map(|c| view! { <div class="cap">{c}</div> })}
                        <div class="sr" aria-live="polite">{announce}</div>
                    </div>
                    <div class="legend">
                        <span><i class="l-sel"></i>{t("Élément sélectionné")}</span>
                        {move || (kabel_core::formats::print_band(&size.get(), a.printer.with(|p| p.head_px)).0 > 0).then(|| view! { <span><i class="l-red"></i>{t("Hors tête 12 mm (non imprimé)")}</span> })}
                        {move || (size.get().kind == SizeKind::Flag).then(|| view! { <span><i class="l-blue"></i>{t("Pli entre les faces")}</span> })}
                        {move || is_u11(&size.get()).then(|| view! { <span><i class="l-queue"></i>{t("Queue 35 × 7 mm (non imprimée)")}</span> })}
                        <span class="desk-only">{t("Glisser pour déplacer · flèches : 0,25 mm · Maj + flèches : 1 mm")}</span>
                    </div>
                    {warnings}
                </div>
            </div>
            <div class="ed-grid">
                <div class="panel">
                    <div class="head">{icon("batch")}<h2>{t("Éléments")}</h2><div class="right">{count}</div></div>
                    <div class="add-row">
                        <select class="input" aria-label=t("Type d'élément") on:change=move |ev| add_type.set(event_target_value(&ev))>
                            {ELEMENT_TYPES.iter().map(|ty| view! { <option value=*ty selected=move || add_type.get() == *ty>{t(type_label(ty))}</option> }).collect_view()}
                        </select>
                        <button class="btn btn-outline" on:click=move |_| add()>{icon("plus")}{t("Ajouter")}</button>
                    </div>
                    <div class="el-list" role="listbox" aria-label=t("Éléments du modèle") tabindex="0" on:keydown=list_keys>{el_list}</div>
                </div>
                <div class="stack">
                    {props}
                    <div class="panel">
                        <div class="head">{icon("hash")}<h2>{t("Champs")}</h2><div class="right">{t("libellé et exemple d'aperçu")}</div></div>
                        {fields_table}
                    </div>
                </div>
            </div>
        </div>
        <div class="actionbar">
            <button class="btn btn-ghost" on:click=move |_| close()>{t("Fermer")}</button>
            <button class="btn btn-primary" on:click=move |_| save()>{icon("check")}{t("Enregistrer")}</button>
        </div>
    }
}

/// Champ numérique d'une propriété (mm) : valeur affichée à la française, enregistrée à la saisie.
fn num_field(tpl: Memo<Template>, i: usize, key: &'static str, label: String, optional: bool) -> impl IntoView {
    let value = Memo::new(move |_| tpl.with(|t| t.elements.get(i).and_then(|el| num_prop(el, key))));
    let id = format!("p-{key}");
    view! {
        <div class="form-row">
            <label for=id.clone()>{label}</label>
            <input id=id class="input mono" inputmode="decimal" prop:value=move || value.get().map(num).unwrap_or_default()
                on:input=move |ev| {
                    let s = event_target_value(&ev);
                    if s.trim().is_empty() && optional {
                        edit_el(i, |el| set_prop(el, key, Value::Null));
                    } else if let Some(v) = parse_num(&s) {
                        edit_el(i, |el| set_prop(el, key, json!(v)));
                    }
                }/>
            {optional.then(|| view! { <span class="aide">{t("vide = auto")}</span> })}
        </div>
    }
}

fn str_prop(el: &LabelElement, key: &str) -> String {
    serde_json::to_value(el).ok().and_then(|v| v.get(key).and_then(Value::as_str).map(String::from)).unwrap_or_default()
}

fn bool_prop(el: &LabelElement, key: &str) -> bool {
    serde_json::to_value(el).ok().and_then(|v| v.get(key).and_then(Value::as_bool)).unwrap_or(false)
}

fn props_panel(
    key: Option<(usize, &'static str)>,
    tpl: Memo<Template>,
    reorder: impl Fn(isize) + Copy + Send + Sync + 'static,
    duplicate: impl Fn() + Copy + Send + Sync + 'static,
    delete: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let Some((i, ty)) = key else {
        return view! {
            <div class="panel">
                <div class="head">{icon("edit")}<h2>{t("Propriétés")}</h2></div>
                <div class="body muted">{t("Sélectionner un élément (liste ou aperçu).")}</div>
            </div>
        }
        .into_any();
    };
    let text_prop = move |k: &'static str| Memo::new(move |_| tpl.with(|t| t.elements.get(i).map(|el| str_prop(el, k)).unwrap_or_default()));
    let flag_prop = move |k: &'static str| Memo::new(move |_| tpl.with(|t| t.elements.get(i).is_some_and(|el| bool_prop(el, k))));
    let set_str = move |k: &'static str| move |ev: leptos::ev::Event| {
        let v = event_target_value(&ev);
        edit_el(i, |el| set_prop(el, k, json!(v)));
    };
    let xy = move || view! { {num_field(tpl, i, "x", t("x (mm)"), false)}{num_field(tpl, i, "y", t("y (mm)"), false)} };
    let wh = move || view! { {num_field(tpl, i, "w", t("Largeur"), false)}{num_field(tpl, i, "h", t("Hauteur"), false)} };
    let fields = match ty {
        "text" => {
            let txt = text_prop("text");
            let align = text_prop("align");
            let bold = flag_prop("bold");
            let inv = flag_prop("invert");
            let group = text_prop("group");
            view! {
                <div class="form-row wide"><label for="p-t">{t("Texte ({{champ}} = variable, retour à la ligne permis)")}</label>
                    <textarea id="p-t" class="input mh64" spellcheck="false" prop:value=move || txt.get() on:input=set_str("text")></textarea></div>
                {xy()}{wh()}
                <div class="form-row"><label for="p-a">{t("Alignement")}</label>
                    <select id="p-a" class="input" on:change=set_str("align")>
                        <option value="left" selected=move || align.get() == "left">{t("Gauche")}</option>
                        <option value="center" selected=move || align.get() == "center">{t("Centré")}</option>
                        <option value="right" selected=move || align.get() == "right">{t("Droite")}</option>
                    </select></div>
                {num_field(tpl, i, "maxSize", t("Police max (mm)"), true)}
                <div class="form-row"><label for="p-g">{t("Groupe d'alignement")}</label>
                    <input id="p-g" class="input mono" autocomplete="off" spellcheck="false" prop:value=move || group.get()
                        on:change=move |ev| {
                            let v = event_target_value(&ev).trim().to_string();
                            edit_el(i, |el| set_prop(el, "group", if v.is_empty() { Value::Null } else { json!(v) }));
                        }/>
                    <span class="aide">{t("Même groupe = même taille de texte")}</span></div>
                <label class="check"><input type="checkbox" prop:checked=move || bold.get() on:change=move |ev| { let c = event_target_checked(&ev); edit_el(i, |el| set_prop(el, "bold", json!(c))) }/>{t("Gras")}</label>
                <label class="check"><input type="checkbox" prop:checked=move || inv.get() on:change=move |ev| { let c = event_target_checked(&ev); edit_el(i, |el| set_prop(el, "invert", if c { json!(true) } else { Value::Null })) }/>{t("Blanc sur noir")}</label>
            }
            .into_any()
        }
        "qr" | "barcode" => {
            let v = text_prop("value");
            view! {
                <div class="form-row wide"><label for="p-v">{t("Contenu ({{champ}} = variable)")}</label>
                    <input id="p-v" class="input mono" spellcheck="false" prop:value=move || v.get() on:input=set_str("value")/></div>
                {xy()}
                {if ty == "qr" { num_field(tpl, i, "size", t("Côté (mm)"), false).into_any() } else { wh().into_any() }}
            }
            .into_any()
        }
        "line" => view! {
            {num_field(tpl, i, "x1", "x1".into(), false)}{num_field(tpl, i, "y1", "y1".into(), false)}
            {num_field(tpl, i, "x2", "x2".into(), false)}{num_field(tpl, i, "y2", "y2".into(), false)}
            {num_field(tpl, i, "t", t("Épaisseur (mm)"), false)}
        }
        .into_any(),
        "frame" => view! {
            {xy()}{wh()}
            {num_field(tpl, i, "t", t("Épaisseur"), false)}{num_field(tpl, i, "r", t("Rayon coins"), false)}
        }
        .into_any(),
        "icon" => {
            let cur = text_prop("icon");
            view! {
                <div class="form-row"><label for="p-i">{t("Icône")}</label>
                    <select id="p-i" class="input" on:change=set_str("icon")>
                        {ICON_NAMES.iter().map(|n| { let k = icon_key(*n); view! { <option value=k selected=move || cur.get() == k>{icon_label(*n, lang())}</option> } }).collect_view()}
                    </select></div>
                {xy()}{num_field(tpl, i, "size", t("Taille (mm)"), false)}
            }
            .into_any()
        }
        _ => {
            let dir = text_prop("dir");
            view! {
                <div class="form-row"><label for="p-d">{t("Sens")}</label>
                    <select id="p-d" class="input" on:change=set_str("dir")>
                        <option value="right" selected=move || dir.get() == "right">{t("Vers la droite →")}</option>
                        <option value="left" selected=move || dir.get() == "left">{t("Vers la gauche ←")}</option>
                        <option value="up" selected=move || dir.get() == "up">{t("Vers le haut ↑")}</option>
                        <option value="down" selected=move || dir.get() == "down">{t("Vers le bas ↓")}</option>
                    </select></div>
                {xy()}{wh()}
            }
            .into_any()
        }
    };
    // étiquette drapeau : sur quelle(s) face(s) se dessine l'élément (« face1 » / « face2 » = une seule, sans miroir)
    let on_faces = tpl.with_untracked(|t| t.size.kind == SizeKind::Flag && t.elements.get(i).is_some_and(|el| el.zone() != Some(Zone::Wrap)));
    let face = Memo::new(move |_| tpl.with(|t| t.elements.get(i).and_then(LabelElement::zone).unwrap_or(Zone::Face)));
    let face_row = on_faces.then(|| {
        view! {
            <div class="form-row"><label for="p-f">{t("Face")}</label>
                <select id="p-f" class="input" on:change=move |ev| {
                    let z = match event_target_value(&ev).as_str() { "face1" => Zone::Face1, "face2" => Zone::Face2, _ => Zone::Face };
                    edit_el(i, |el| with_zone(el, Some(z)));
                }>
                    <option value="face" selected=move || face.get() == Zone::Face>{t("Les deux faces")}</option>
                    <option value="face1" selected=move || face.get() == Zone::Face1>{t("Face 1 seulement")}</option>
                    <option value="face2" selected=move || face.get() == Zone::Face2>{t("Face 2 seulement")}</option>
                </select></div>
        }
    });
    let ic = type_icon(ty);
    view! {
        <div class="panel">
            <div class="head">
                <svg class="ico" aria-hidden="true" inner_html=format!("<use href=\"#i-{ic}\"></use>")></svg>
                <h2>{tp("Propriétés — {type}", &[("type", t(type_label(ty)))])}</h2>
                <div class="right">
                    <button class="icon-btn" title=t("Dessiner plus tôt (dessous)") aria-label=t("Dessiner plus tôt (dessous)") on:click=move |_| reorder(-1)>{icon("up1")}</button>
                    <button class="icon-btn" title=t("Dessiner plus tard (dessus)") aria-label=t("Dessiner plus tard (dessus)") on:click=move |_| reorder(1)>{icon("down1")}</button>
                    <button class="btn btn-ghost btn-sm" on:click=move |_| duplicate()>{icon("copy")}{t("Dupliquer")}</button>
                    <button class="btn btn-danger btn-sm" on:click=move |_| delete()>{icon("trash")}{t("Supprimer")}</button>
                </div>
            </div>
            <div class="body"><div class="form-grid g3">{fields}{face_row}</div></div>
        </div>
    }
    .into_any()
}

#[allow(dead_code)]
const _U11: LabelSize = U11;
