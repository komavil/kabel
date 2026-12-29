// SPDX-License-Identifier: AGPL-3.0-or-later
//! Interface Leptos : coquille (barre du haut, onglets, bandeaux, fenêtre imprimante, dialogues, toasts) et vues.

pub mod about;
pub mod backup;
pub mod batch;
pub mod common;
pub mod editor;
pub mod history;
pub mod label;
pub mod maj;
pub mod ports;
pub mod shell;
pub mod templates;

use crate::state::{app, Route};
use leptos::prelude::*;

/// Racine de l'application.
#[component]
pub fn App() -> impl IntoView {
    let a = app();
    let r = a.route;
    view! {
        {shell::topbar()}
        {shell::navtabs()}
        {shell::banners()}
        <main id="main">
            <Show when=move || a.ready.get() fallback=|| view! { <div class="page"><div class="muted">{crate::i18n::t("Chargement…")}</div></div> }>
                // vues gardées montées (l'état de chaque vue est conservé en changeant d'onglet)
                <section class="view page has-actionbar" class:active=move || r.get() == Route::Label aria-labelledby="h-etiq">{label::view()}</section>
                <section class="view page has-actionbar" class:active=move || r.get() == Route::Batch aria-labelledby="h-lot">{batch::view()}</section>
                <section class="view page" class:active=move || r.get() == Route::Templates aria-labelledby="h-mod">{templates::view()}</section>
                <section class="view page has-actionbar" class:active=move || r.get() == Route::Editor aria-labelledby="h-ed">{editor::view()}</section>
                <section class="view page" class:active=move || r.get() == Route::History aria-labelledby="h-his">{history::view()}</section>
                <section class="view page" class:active=move || r.get() == Route::About aria-labelledby="h-ap">{about::view()}</section>
                <section class="view page" class:active=move || r.get() == Route::Ports aria-labelledby="h-ports">{ports::view()}</section>
                <section class="view page" class:active=move || r.get() == Route::Backup aria-labelledby="h-bak">{backup::view()}</section>
                <section class="view page" class:active=move || r.get() == Route::Update aria-labelledby="h-maj">{maj::view()}</section>
            </Show>
        </main>
        {shell::bottom_nav()}
        {shell::printer_pop()}
        {shell::picker()}
        {shell::confirm_dialog()}
        {shell::maj_consent()}
        {shell::toasts()}
    }
}
