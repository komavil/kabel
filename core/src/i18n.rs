// SPDX-License-Identifier: AGPL-3.0-or-later
//! Langue de l'interface (français / anglais), portage de `src/i18n.ts`.
//!
//! La clé d'un texte EST le texte français ; le dictionnaire anglais (`i18n_en.json`, copie exacte de l'objet `EN`
//! de `src/i18n.ts`, complété par `i18n_en_extra.json` pour les textes propres à kabel-core : format U11…) donne
//! la traduction. Paramètres `{nom}` remplacés dans les deux langues. Clé absente = français.
//!
//! Différence avec le TypeScript : la langue n'est pas une variable globale fixée au chargement. Chaque fonction qui
//! produit un libellé prend la langue en paramètre (`builtin_templates(lang)`, `formats(lang)`…), et les erreurs /
//! avertissements sont des [`Msg`] (clé + paramètres) que l'interface traduit au moment de l'afficher.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

/// Langue de l'interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Fr,
    En,
}

/// Langues proposées (code, nom affiché).
pub const LANGS: [(Lang, &str); 2] = [(Lang::Fr, "Français"), (Lang::En, "English")];

/// Clé de stockage local du choix de langue (`localStorage`).
pub const LANG_KEY: &str = "kabel.langue";

impl Lang {
    /// Code court (`fr`, `en`).
    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
        }
    }

    /// `fr` / `en` → langue ; autre valeur → `None`.
    pub fn from_code(code: &str) -> Option<Lang> {
        match code {
            "fr" => Some(Lang::Fr),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// Locale des dates et nombres affichés.
    pub fn locale(self) -> &'static str {
        match self {
            Lang::Fr => "fr-FR",
            Lang::En => "en-GB",
        }
    }

    /// Choix de la langue comme `detect()` du TypeScript : valeur enregistrée (`fr` / `en`) si présente, sinon
    /// langue du navigateur (français si elle commence par « fr » suivi d'une fin de mot, anglais sinon).
    pub fn detect(stored: Option<&str>, navigator_language: &str) -> Lang {
        if let Some(l) = stored.and_then(Lang::from_code) {
            return l;
        }
        let n = navigator_language.as_bytes();
        let fr = n.len() >= 2
            && n[..2].eq_ignore_ascii_case(b"fr")
            && n.get(2).is_none_or(|c| !(c.is_ascii_alphanumeric() || *c == b'_'));
        if fr {
            Lang::Fr
        } else {
            Lang::En
        }
    }
}

static DICT_JSON: &str = include_str!("i18n_en.json");
static DICT_EXTRA_JSON: &str = include_str!("i18n_en_extra.json");

/// Paires (français, anglais) dans l'ordre, et index par clé française.
type Dict = (Vec<(String, String)>, HashMap<String, usize>);

fn dict() -> &'static Dict {
    static D: OnceLock<Dict> = OnceLock::new();
    D.get_or_init(|| {
        let mut pairs: Vec<(String, String)> = serde_json::from_str(DICT_JSON).expect("i18n_en.json valide");
        let extra: Vec<(String, String)> = serde_json::from_str(DICT_EXTRA_JSON).expect("i18n_en_extra.json valide");
        pairs.extend(extra);
        let index = pairs.iter().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect();
        (pairs, index)
    })
}

/// Dictionnaire anglais complet (texte français → anglais) : celui de `src/i18n.ts` dans son ordre, puis les ajouts
/// de kabel-core.
pub fn dictionary() -> &'static [(String, String)] {
    &dict().0
}

/// Texte dans la langue voulue, sans paramètres (clé absente du dictionnaire = français).
pub fn translate(lang: Lang, fr: &str) -> &str {
    match lang {
        Lang::Fr => fr,
        Lang::En => {
            let (pairs, index) = dict();
            index.get(fr).map(|&i| pairs[i].1.as_str()).unwrap_or(fr)
        }
    }
}

/// Remplace `{nom}` par la valeur du paramètre (`\{(\w+)\}` ; paramètre inconnu = laissé tel quel).
pub fn format(s: &str, params: &[(&str, String)]) -> String {
    if params.is_empty() {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let name_len = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
        if name_len > 0 && after.as_bytes().get(name_len) == Some(&b'}') {
            let name = &after[..name_len];
            match params.iter().find(|(k, _)| *k == name) {
                Some((_, v)) => out.push_str(v),
                None => {
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            }
            rest = &after[name_len + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// `tr(texte français, paramètres)` du TypeScript, avec la langue explicite.
pub fn tr(lang: Lang, fr: &str, params: &[(&str, String)]) -> String {
    format(translate(lang, fr), params)
}

/// Nombre affiché comme `String(n)` en JavaScript pour les valeurs courantes (entier sans « .0 »).
pub fn js_number(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e21 {
        format!("{}", n as i128)
    } else {
        format!("{n}")
    }
}

/// Valeur d'un paramètre de message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Param {
    Text(String),
    Num(f64),
    /// Message imbriqué, traduit dans la même langue que le message parent.
    Msg(Box<Msg>),
}

impl Param {
    fn text(&self, lang: Lang) -> String {
        match self {
            Param::Text(s) => s.clone(),
            Param::Num(n) => js_number(*n),
            Param::Msg(m) => m.text(lang),
        }
    }
}

impl From<&str> for Param {
    fn from(s: &str) -> Self {
        Param::Text(s.to_string())
    }
}
impl From<String> for Param {
    fn from(s: String) -> Self {
        Param::Text(s)
    }
}
impl From<f64> for Param {
    fn from(n: f64) -> Self {
        Param::Num(n)
    }
}
impl From<usize> for Param {
    fn from(n: usize) -> Self {
        Param::Num(n as f64)
    }
}
impl From<i64> for Param {
    fn from(n: i64) -> Self {
        Param::Num(n as f64)
    }
}
impl From<u32> for Param {
    fn from(n: u32) -> Self {
        Param::Num(f64::from(n))
    }
}
impl From<Msg> for Param {
    fn from(m: Msg) -> Self {
        Param::Msg(Box::new(m))
    }
}

/// Message traduisible : clé française + paramètres. Sert d'erreur et d'avertissement dans tout le crate ;
/// l'interface l'affiche avec [`Msg::text`]. `Display` donne le français.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Msg {
    pub key: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<(String, Param)>,
}

impl Msg {
    pub fn new(key: &str) -> Msg {
        Msg { key: key.to_string(), params: Vec::new() }
    }

    /// Ajoute un paramètre `{name}`.
    pub fn with(mut self, name: &str, value: impl Into<Param>) -> Msg {
        self.params.push((name.to_string(), value.into()));
        self
    }

    /// Texte dans la langue voulue.
    pub fn text(&self, lang: Lang) -> String {
        let params: Vec<(&str, String)> = self.params.iter().map(|(k, v)| (k.as_str(), v.text(lang))).collect();
        format(translate(lang, &self.key), &params)
    }
}

impl fmt::Display for Msg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text(Lang::Fr))
    }
}

impl std::error::Error for Msg {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_parametres() {
        assert_eq!(tr(Lang::Fr, "Densité {n}", &[("n", "2".into())]), "Densité 2");
        assert_eq!(tr(Lang::En, "Densité {n}", &[("n", "2".into())]), "Density 2");
        assert_eq!(format("{n} / {n:3}", &[("nom", "x".into())]), "{n} / {n:3}");
        assert_eq!(format("a {x} {y} {", &[("x", "1".into())]), "a 1 {y} {");
    }

    #[test]
    fn detection() {
        assert_eq!(Lang::detect(Some("en"), "fr-FR"), Lang::En);
        assert_eq!(Lang::detect(None, "fr-BE"), Lang::Fr);
        assert_eq!(Lang::detect(None, "FR"), Lang::Fr);
        assert_eq!(Lang::detect(None, "de-DE"), Lang::En);
        assert_eq!(Lang::detect(Some("xx"), "fra"), Lang::En);
    }

    #[test]
    fn message_imbrique() {
        let m = Msg::new("QR impossible : {e}").with("e", Msg::new("Code-barres vide."));
        assert_eq!(m.text(Lang::En), "QR code failed: Empty barcode.");
        assert_eq!(m.to_string(), "QR impossible : Code-barres vide.");
        assert_eq!(js_number(11.4), "11.4");
        assert_eq!(js_number(12.0), "12");
    }
}
