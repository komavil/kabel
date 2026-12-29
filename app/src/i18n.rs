// SPDX-License-Identifier: AGPL-3.0-or-later
//! Textes de l'interface (français / anglais).
//!
//! Même principe que le cœur (`kabel_core::i18n`) : la clé est le texte français. Les textes propres à la nouvelle
//! interface (`i18n_app.json`, paires français → anglais) sont cherchés d'abord, puis le dictionnaire du cœur
//! (celui de kabel 1.x, plus les ajouts du cœur). Clé absente des deux = français.

use kabel_core::i18n::{format, translate, Lang, Msg};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

static APP_JSON: &str = include_str!("i18n_app.json");

/// Dictionnaire propre à l'interface (texte français → anglais), dans l'ordre du fichier.
pub fn app_dictionary() -> &'static [(String, String)] {
    &dict().0
}

type Dict = (Vec<(String, String)>, HashMap<String, usize>);

fn dict() -> &'static Dict {
    static D: OnceLock<Dict> = OnceLock::new();
    D.get_or_init(|| {
        let pairs: Vec<(String, String)> = serde_json::from_str(APP_JSON).expect("i18n_app.json valide");
        let index = pairs.iter().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect();
        (pairs, index)
    })
}

thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::Fr) };
}

/// Langue de l'interface (fixée au démarrage ; changer de langue recharge la page).
pub fn lang() -> Lang {
    LANG.with(Cell::get)
}

pub fn set_lang(l: Lang) {
    LANG.with(|c| c.set(l));
}

/// Traduction d'un texte dans une langue donnée.
pub fn translate_in(l: Lang, fr: &str) -> String {
    if l == Lang::Fr {
        return fr.to_string();
    }
    let (pairs, index) = dict();
    match index.get(fr) {
        Some(&i) => pairs[i].1.clone(),
        None => translate(l, fr).to_string(),
    }
}

/// Texte dans la langue de l'interface.
pub fn t(fr: &str) -> String {
    translate_in(lang(), fr)
}

/// Texte avec paramètres `{nom}`.
pub fn tp(fr: &str, params: &[(&str, String)]) -> String {
    format(&t(fr), params)
}

/// Message du cœur (erreur, avertissement) dans la langue de l'interface.
pub fn msg(m: &Msg) -> String {
    m.text(lang())
}

/// Nombre écrit à la française (virgule décimale) ou à l'anglaise, sans zéros inutiles.
pub fn num(v: f64) -> String {
    let s = kabel_core::i18n::js_number((v * 1000.0).round() / 1000.0);
    if lang() == Lang::Fr {
        s.replace('.', ",")
    } else {
        s
    }
}
