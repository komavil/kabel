// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vue « Sauvegarde de l'application » (#/sauvegarde, ouverte depuis À propos) : fichier `.kbak` chiffré avec tout
//! l'état de kabel (différent de l'export des modèles).
//!
//! - Appli installée : destination (dossier local, partage SMB monté ou chemin UNC, NFS monté), « Tester la
//!   destination », rétention, sauvegarde au démarrage et/ou toutes les 24 h, phrase de passe gardée chiffrée,
//!   dernière réussite / dernier échec, « Sauvegarder maintenant », restauration depuis la destination ou un fichier.
//! - PWA : export (fichier téléchargé) et import manuels seulement.
//!
//! Restauration : contrôles (appli, version ≤ installée, phrase, intégrité), aperçu, sauvegarde automatique de
//! l'état courant, remplacement, rechargement.

use super::common::{icon, icon_cls};
use crate::backup::{self, Config, Info, Listed, Preview};
use crate::i18n::{lang, t, tp};
use crate::platform::{download, is_tauri, local_date};
use crate::state::{self, app, toast, Route, ToastKind};
use kabel_core::kbak::Opened;
use leptos::prelude::*;
use leptos::task::spawn_local;

/// Longueur minimale de la phrase de passe.
const MIN_PASS: usize = 8;

fn date(iso: &str) -> String {
    local_date(&wasm_bindgen::JsValue::from_str(iso), lang().locale())
}

fn size_text(n: u64) -> String {
    if n < 1024 {
        tp("{n} octets", &[("n", n.to_string())])
    } else if n < 1024 * 1024 {
        tp("{n} Ko", &[("n", format!("{:.1}", n as f64 / 1024.0))])
    } else {
        tp("{n} Mo", &[("n", format!("{:.1}", n as f64 / 1024.0 / 1024.0))])
    }
}

fn check_new_pass(p: &str, p2: &str) -> Result<(), String> {
    if p.chars().count() < MIN_PASS {
        return Err(tp("La phrase de passe doit faire au moins {n} caractères.", &[("n", MIN_PASS.to_string())]));
    }
    if p != p2 {
        return Err(t("Les deux phrases de passe sont différentes."));
    }
    Ok(())
}

/// Fichier à restaurer : choisi sur l'appareil, ou pris dans la destination (appli installée).
#[derive(Clone, Debug, PartialEq)]
enum Source {
    File { name: String, bytes: Vec<u8> },
    Dest { name: String },
}

impl Source {
    fn name(&self) -> String {
        match self {
            Source::File { name, .. } | Source::Dest { name } => name.clone(),
        }
    }
}

fn preview_view(p: Preview) -> impl IntoView {
    let yes_no = |b: bool| if b { t("oui") } else { t("non") };
    view! {
        <ul class="spec-list">
            <li><span class="k">{t("Application")}</span><span class="v mono">{p.app.clone()}</span></li>
            <li><span class="k">{t("Version")}</span><span class="v mono">{p.version.clone()}</span></li>
            <li><span class="k">{t("Créée le")}</span><span class="v">{date(&p.created)}</span></li>
            <li><span class="k">{t("Poste")}</span><span class="v mono">{p.host.clone()}</span></li>
            <li><span class="k">{t("Modèles personnels")}</span><span class="v">{p.templates}</span></li>
            <li><span class="k">{t("Impressions (historique)")}</span><span class="v">{p.history}</span></li>
            <li><span class="k">{t("Réglages et valeurs saisies")}</span><span class="v">{yes_no(p.settings)}</span></li>
            <li><span class="k">{t("Préférences locales (langue, thème…)")}</span><span class="v">{p.local_keys}</span></li>
            <li><span class="k">{t("Lot en cours")}</span><span class="v">{tp("{n} ligne(s)", &[("n", p.batch_rows.to_string())])}</span></li>
            <li><span class="k">{t("Réglages de la sauvegarde planifiée")}</span><span class="v">{yes_no(p.schedule)}</span></li>
            <li><span class="k">{t("Intégrité")}</span><span class="v"><span class="st ok">{tp("{n} élément(s) vérifiés (SHA-256), {s}", &[("n", p.files.to_string()), ("s", size_text(p.bytes))])}</span></span></li>
        </ul>
    }
}

pub fn view() -> impl IntoView {
    let a = app();
    let tauri = is_tauri();

    // ---- état commun
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    // export PWA / phrase gardée (appli installée)
    let pass1 = RwSignal::new(String::new());
    let pass2 = RwSignal::new(String::new());
    // restauration
    let source = RwSignal::new(None::<Source>);
    let rpass = RwSignal::new(String::new());
    let opened = RwSignal::new(None::<(Opened, Preview)>);
    let rerror = RwSignal::new(None::<String>);

    // ---- appli installée
    let info = RwSignal::new(None::<Info>);
    let cfg = RwSignal::new(Config::default());
    let list = RwSignal::new(Vec::<Listed>::new());
    let test_msg = RwSignal::new(None::<Result<String, String>>);
    let refresh = move || {
        if !tauri {
            return;
        }
        spawn_local(async move {
            match backup::info().await {
                Ok(i) => {
                    cfg.set(i.config.clone());
                    info.set(Some(i));
                }
                Err(e) => error.set(Some(e)),
            }
            match backup::list().await {
                Ok(l) => list.set(l),
                Err(e) => {
                    list.set(Vec::new());
                    error.set(Some(e));
                }
            }
        });
    };
    // relire à l'ouverture de la vue et après chaque sauvegarde planifiée
    Effect::new(move |_| {
        let _ = a.backup_tick.get();
        if a.route.get() == Route::Backup {
            refresh();
        }
    });

    let reset_restore = move || {
        opened.set(None);
        rerror.set(None);
    };

    // ---- actions
    let export_pwa = move || {
        let (p, p2) = (pass1.get_untracked(), pass2.get_untracked());
        if let Err(e) = check_new_pass(&p, &p2) {
            error.set(Some(e));
            return;
        }
        error.set(None);
        busy.set(true);
        spawn_local(async move {
            match backup::build_file(&p).await {
                Ok((name, bytes)) => {
                    download(&name, &bytes, "application/octet-stream");
                    toast(ToastKind::Ok, tp("Sauvegarde « {f} » téléchargée.", &[("f", name)]));
                }
                Err(e) => error.set(Some(e)),
            }
            busy.set(false);
        });
    };
    let save_cfg = move || {
        let c = cfg.get_untracked();
        spawn_local(async move {
            match backup::set_config(&c).await {
                Ok(()) => {
                    toast(ToastKind::Ok, t("Réglages de la sauvegarde enregistrés."));
                    refresh();
                }
                Err(e) => error.set(Some(e)),
            }
        });
    };
    let save_pass = move || {
        let (p, p2) = (pass1.get_untracked(), pass2.get_untracked());
        if let Err(e) = check_new_pass(&p, &p2) {
            error.set(Some(e));
            return;
        }
        error.set(None);
        spawn_local(async move {
            match backup::set_passphrase(&p).await {
                Ok(()) => {
                    pass1.set(String::new());
                    pass2.set(String::new());
                    toast(ToastKind::Ok, t("Phrase de passe enregistrée (chiffrée sur ce poste)."));
                    refresh();
                }
                Err(e) => error.set(Some(e)),
            }
        });
    };
    let forget_pass = move || {
        spawn_local(async move {
            match backup::set_passphrase("").await {
                Ok(()) => {
                    toast(ToastKind::Info, t("Phrase de passe oubliée : plus de sauvegarde planifiée."));
                    refresh();
                }
                Err(e) => error.set(Some(e)),
            }
        });
    };
    let test_dest = move || {
        let d = cfg.with_untracked(|c| c.dir.clone());
        test_msg.set(None);
        spawn_local(async move {
            test_msg.set(Some(backup::test_destination(&d).await));
        });
    };
    let run_now = move || {
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            // réglages saisis enregistrés d'abord : la sauvegarde va là où l'écran l'indique
            let c = cfg.get_untracked();
            let r = match backup::set_config(&c).await {
                Ok(()) => backup::run("", true).await,
                Err(e) => Err(e),
            };
            match r {
                Ok(r) => toast(ToastKind::Ok, tp("Sauvegarde écrite : {f}", &[("f", r.file)])),
                Err(e) => error.set(Some(tp("Sauvegarde impossible : {e}", &[("e", e)]))),
            }
            busy.set(false);
            refresh();
        });
    };
    let pick = move || {
        spawn_local(async move {
            match backup::pick_file().await {
                Some(Ok((name, bytes))) => {
                    reset_restore();
                    source.set(Some(Source::File { name, bytes }));
                }
                Some(Err(e)) => rerror.set(Some(e)),
                None => {}
            }
        });
    };
    let verify = move || {
        let Some(src) = source.get_untracked() else { return };
        let p = rpass.get_untracked();
        reset_restore();
        if p.is_empty() {
            rerror.set(Some(t("Saisissez la phrase de passe de cette sauvegarde.")));
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let bytes = match src {
                Source::File { bytes, .. } => Ok(bytes),
                Source::Dest { name } => backup::read(&name).await,
            };
            let r = bytes.and_then(|b| backup::open(&b, &p)).and_then(|o| backup::preview(&o).map(|pv| (o, pv)));
            match r {
                Ok(x) => opened.set(Some(x)),
                Err(e) => rerror.set(Some(e)),
            }
            busy.set(false);
        });
    };
    let restore = move || {
        let Some((o, _)) = opened.get_untracked() else { return };
        let p = rpass.get_untracked();
        busy.set(true);
        rerror.set(None);
        spawn_local(async move {
            // 1. sauvegarde automatique de l'état courant (abandon si elle échoue)
            let before = if tauri {
                let keep = info.with_untracked(|i| i.as_ref().is_some_and(|i| i.has_passphrase));
                backup::run(if keep { "" } else { &p }, false).await.map(|r| r.file)
            } else {
                backup::build_file(&p).await.map(|(name, bytes)| {
                    download(&name, &bytes, "application/octet-stream");
                    name
                })
            };
            match before {
                Ok(f) => toast(ToastKind::Info, tp("État courant sauvegardé avant restauration : {f}", &[("f", f)])),
                Err(e) => {
                    rerror.set(Some(tp("Restauration annulée : la sauvegarde préalable de l'état courant a échoué ({e}).", &[("e", e)])));
                    busy.set(false);
                    return;
                }
            }
            // 2. remplacement puis rechargement
            if let Err(e) = backup::apply(&o).await {
                rerror.set(Some(tp("Restauration impossible : {e}", &[("e", e)])));
                busy.set(false);
            }
        });
    };

    // ---- vues
    let err_view = move |s: RwSignal<Option<String>>| move || s.get().map(|e| view! { <div class="note warn" role="alert">{e}</div> });
    let pass_fields = move |id: &'static str| {
        view! {
            <div class="form-row"><label for=format!("{id}-1")>{t("Phrase de passe")}</label>
                <input id=format!("{id}-1") class="input" type="password" autocomplete="new-password" prop:value=move || pass1.get() on:input=move |e| pass1.set(event_target_value(&e))/>
                <span class="aide">{tp("Au moins {n} caractères. Sans elle, la sauvegarde est illisible : notez-la ailleurs.", &[("n", MIN_PASS.to_string())])}</span></div>
            <div class="form-row"><label for=format!("{id}-2")>{t("Confirmer la phrase de passe")}</label>
                <input id=format!("{id}-2") class="input" type="password" autocomplete="new-password" prop:value=move || pass2.get() on:input=move |e| pass2.set(event_target_value(&e))/></div>
        }
    };

    let explain = view! {
        <div class="note">
            {t("La sauvegarde de l'application est un fichier .kbak chiffré (AES-256-GCM, phrase de passe) qui contient tout l'état de kabel : modèles personnels, historique des impressions, réglages et valeurs saisies, préférences (langue, thème, mises à jour, dernière imprimante), lot en cours et, dans l'appli installée, les réglages de la sauvegarde planifiée. Ce n'est pas l'export des modèles (fichier JSON de configuration, dans Modèles) : la sauvegarde remet kabel exactement dans son état.")}
        </div>
    };

    let pwa_panels = move || {
        view! {
            <div class="panel">
                <div class="head">{icon("download")}<h2>{t("Exporter une sauvegarde")}</h2></div>
                <div class="body stack g12">
                    {pass_fields("bk-p")}
                    {err_view(error)}
                    <div class="form-actions">
                        <button class="btn btn-primary" disabled=move || busy.get() on:click=move |_| export_pwa()>
                            {move || if busy.get() { icon_cls("spinner", "spin").into_any() } else { icon("download").into_any() }}{t("Télécharger la sauvegarde (.kbak)")}</button>
                    </div>
                    <div class="note">{t("Version web : pas de sauvegarde planifiée, le navigateur ne peut pas écrire dans un dossier en tâche de fond. Copiez le fichier téléchargé sur votre NAS, ou utilisez l'appli installée (Windows, Android) pour une sauvegarde régulière vers un dossier ou un partage réseau.")}</div>
                </div>
            </div>
        }
    };

    let status_view = move || {
        info.get().map(|i| {
            let ok = match &i.status.last_ok {
                Some(d) => view! { <span class="st ok">{date(d)}</span> }.into_any(),
                None => view! { <span class="muted">{t("jamais")}</span> }.into_any(),
            };
            let file = i.status.last_file.clone().map(|f| view! { <li><span class="k">{t("Dernier fichier")}</span><span class="v mono w60">{f}</span></li> });
            let fail = i.status.last_error.clone().map(|e| {
                let when = i.status.last_error_at.clone().map(|d| date(&d)).unwrap_or_default();
                view! { <li><span class="k">{t("Dernier échec")}</span><span class="v w60"><span class="st ko">{when}</span>" "<span class="danger-text">{e}</span></span></li> }
            });
            let pass = if i.has_passphrase {
                view! { <span class="st ok">{t("enregistrée, chiffrée sur ce poste")}</span> }.into_any()
            } else {
                view! { <span class="st warn">{t("aucune : pas de sauvegarde planifiée")}</span> }.into_any()
            };
            view! {
                <ul class="spec-list">
                    <li><span class="k">{t("Dernière réussite")}</span><span class="v">{ok}</span></li>
                    {file}
                    {fail}
                    <li><span class="k">{t("Phrase de passe")}</span><span class="v">{pass}</span></li>
                    <li><span class="k">{t("Poste")}</span><span class="v mono">{i.host.clone()}</span></li>
                </ul>
            }
        })
    };

    let dest_hint = move || {
        info.with(|i| match i.as_ref().map(|i| i.platform.as_str()) {
            Some("android") => t("Android : dossier de l'appli sur l'appareil (Android/data/…/files/Documents), copiable par câble USB ; effacé si l'appli est désinstallée. Partages réseau non pris en charge."),
            Some("windows") => t("Dossier local, lecteur réseau ou chemin UNC d'un partage SMB, par ex. \\\\nas\\sauvegardes\\kabel (droits d'écriture du compte Windows)."),
            _ => t("Dossier local ou partage monté (SMB / CIFS, NFS), par ex. /mnt/nas/kabel."),
        })
    };

    let tauri_panels = move || {
        let def = move || info.with(|i| i.as_ref().map(|i| i.default_dir.clone()).unwrap_or_default());
        let has_pass = move || info.with(|i| i.as_ref().is_some_and(|i| i.has_passphrase));
        let android = move || info.with(|i| i.as_ref().is_some_and(|i| i.platform == "android"));
        view! {
            <div class="panel">
                <div class="head">{icon("refresh")}<h2>{t("Sauvegarde planifiée")}</h2></div>
                <div class="body stack g12">
                    {status_view}
                    <div class="form-row wide"><label for="bk-dir">{t("Dossier de destination")}</label>
                        <input id="bk-dir" class="input mono" spellcheck="false" prop:value=move || cfg.with(|c| c.dir.clone())
                            prop:readonly=android on:input=move |e| { cfg.update(|c| c.dir = event_target_value(&e)); test_msg.set(None); }/>
                        <span class="aide">{dest_hint}" "{move || tp("Vide = {d}", &[("d", def())])}</span></div>
                    <div class="form-actions">
                        <button class="btn btn-ghost" on:click=move |_| test_dest()>{icon("check")}{t("Tester la destination")}</button>
                        {move || test_msg.get().map(|r| match r {
                            Ok(d) => view! { <span class="st ok">{tp("Écriture, relecture et suppression réussies dans {d}", &[("d", d)])}</span> }.into_any(),
                            Err(e) => view! { <span class="danger-text">{tp("Destination inutilisable : {e}", &[("e", e)])}</span> }.into_any(),
                        })}
                    </div>
                    <div class="form-row"><label for="bk-ret">{t("Sauvegardes gardées (rétention)")}</label>
                        <input id="bk-ret" class="input mono w44" inputmode="numeric" prop:value=move || cfg.with(|c| c.retention.to_string())
                            on:input=move |e| if let Some(n) = crate::model::parse_num(&event_target_value(&e)) { cfg.update(|c| c.retention = (n.max(1.0) as usize).min(365)) }/>
                        <span class="aide">{t("Les plus anciennes sauvegardes de ce poste sont supprimées au-delà (défaut 14, 1 à 365). Les autres fichiers du dossier ne sont jamais touchés.")}</span></div>
                    <label class="check"><input type="checkbox" prop:checked=move || cfg.with(|c| c.on_start) on:change=move |e| cfg.update(|c| c.on_start = event_target_checked(&e))/>{t("Sauvegarder à chaque démarrage de kabel")}</label>
                    <label class="check"><input type="checkbox" prop:checked=move || cfg.with(|c| c.daily) on:change=move |e| cfg.update(|c| c.daily = event_target_checked(&e))/>{t("Sauvegarder toutes les 24 h tant que kabel est ouvert")}</label>
                    <div class="form-actions">
                        <button class="btn btn-ghost" on:click=move |_| save_cfg()>{icon("check")}{t("Enregistrer les réglages")}</button>
                        <button class="btn btn-primary" disabled=move || busy.get() || !has_pass() on:click=move |_| run_now()>
                            {move || if busy.get() { icon_cls("spinner", "spin").into_any() } else { icon("download").into_any() }}{t("Sauvegarder maintenant")}</button>
                    </div>
                    {err_view(error)}
                </div>
            </div>
            <div class="panel">
                <div class="head">{icon("gear")}<h2>{t("Phrase de passe des sauvegardes")}</h2></div>
                <div class="body stack g12">
                    <div class="muted">{t("Gardée sur ce poste, chiffrée (DPAPI du compte sous Windows, clé locale privée ailleurs), jamais réaffichée. Elle chiffre les sauvegardes planifiées et celles faites avec « Sauvegarder maintenant ».")}</div>
                    {pass_fields("bk-s")}
                    <div class="form-actions">
                        <button class="btn btn-ghost" on:click=move |_| save_pass()>{icon("check")}{t("Enregistrer la phrase de passe")}</button>
                        {move || has_pass().then(|| view! { <button class="btn btn-ghost" on:click=move |_| forget_pass()>{icon("trash")}{t("Oublier la phrase de passe")}</button> })}
                    </div>
                </div>
            </div>
        }
    };

    let dest_list = move || {
        if !tauri {
            return None;
        }
        let items = list.get();
        Some(if items.is_empty() {
            view! { <div class="muted">{t("Aucune sauvegarde dans la destination.")}</div> }.into_any()
        } else {
            let rows = items
                .into_iter()
                .map(|l| {
                    let name = l.name.clone();
                    let n2 = name.clone();
                    let sel = move || source.with(|s| matches!(s, Some(Source::Dest { name }) if *name == n2));
                    let when = l.created.as_deref().map(date).unwrap_or_else(|| t("en-tête illisible"));
                    let ver = l.version.clone().unwrap_or_default();
                    let host = l.host.clone().unwrap_or_default();
                    view! {
                        <tr>
                            <td>{when}</td><td class="mono">{host}</td><td class="mono">{ver}</td><td class="num">{size_text(l.size)}</td>
                            <td class="right"><button class="btn btn-ghost btn-sm" aria-pressed=move || sel().to_string()
                                on:click=move |_| { reset_restore(); source.set(Some(Source::Dest { name: name.clone() })); }>{t("Choisir")}</button></td>
                        </tr>
                    }
                })
                .collect_view();
            view! {
                <div class="table-wrap"><table class="tbl">
                    <thead><tr><th>{t("Date")}</th><th>{t("Poste")}</th><th>{t("Version")}</th><th class="num">{t("Taille")}</th><th></th></tr></thead>
                    <tbody>{rows}</tbody>
                </table></div>
            }
            .into_any()
        })
    };

    let restore_panel = move || {
        view! {
            <div class="panel">
                <div class="head">{icon("upload")}<h2>{t("Restaurer une sauvegarde")}</h2></div>
                <div class="body stack g12">
                    {dest_list}
                    <div class="form-actions">
                        <button class="btn btn-ghost" on:click=move |_| pick()>{icon("file")}{t("Choisir un fichier .kbak…")}</button>
                        {move || tauri.then(|| view! { <button class="btn btn-ghost" on:click=move |_| refresh()>{icon("refresh")}{t("Actualiser la liste")}</button> })}
                    </div>
                    {move || source.get().map(|s| view! { <div>{t("Fichier choisi :")}" "<b class="mono">{s.name()}</b></div> })}
                    <div class="form-row"><label for="bk-r">{t("Phrase de passe de cette sauvegarde")}</label>
                        <input id="bk-r" class="input" type="password" autocomplete="off" prop:value=move || rpass.get()
                            on:input=move |e| { rpass.set(event_target_value(&e)); reset_restore(); }/></div>
                    <div class="form-actions">
                        <button class="btn btn-ghost" disabled=move || busy.get() || source.with(Option::is_none) on:click=move |_| verify()>{icon("search")}{t("Vérifier et afficher le contenu")}</button>
                    </div>
                    {err_view(rerror)}
                    {move || opened.get().map(|(_, p)| view! {
                        <div class="stack g10">
                            {preview_view(p)}
                            <div class="note warn">{if tauri {
                                t("Restaurer remplace toutes les données de kabel sur ce poste par celles de la sauvegarde. L'état courant est d'abord sauvegardé dans la destination, puis kabel redémarre son interface.")
                            } else {
                                t("Restaurer remplace toutes les données de kabel dans ce navigateur par celles de la sauvegarde. L'état courant est d'abord téléchargé (même phrase de passe), puis l'interface se recharge.")
                            }}</div>
                            <div class="form-actions">
                                <button class="btn btn-primary" disabled=move || busy.get() on:click=move |_| restore()>
                                    {move || if busy.get() { icon_cls("spinner", "spin").into_any() } else { icon("upload").into_any() }}{t("Restaurer cette sauvegarde")}</button>
                            </div>
                        </div>
                    })}
                </div>
            </div>
        }
    };

    view! {
        <div class="page-head">
            <div><h1 id="h-bak">{t("Sauvegarde de l'application")}</h1>
                <div class="sub">{if tauri { t("Sauvegarde complète, planifiée vers un dossier ou un partage réseau, et restauration.") } else { t("Sauvegarde complète téléchargée et restauration (version web).") }}</div></div>
            <div class="right"><button class="btn btn-ghost" on:click=|_| state::go(Route::About)>{icon("right")}{t("Retour à À propos")}</button></div>
        </div>
        <div class="stack">
            {explain}
            <div class="about-grid">
                <div class="stack">{move || if tauri { tauri_panels().into_any() } else { pwa_panels().into_any() }}</div>
                <div class="stack">{restore_panel}</div>
            </div>
        </div>
    }
}
