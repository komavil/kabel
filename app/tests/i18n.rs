// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tous les textes de l'interface ont une traduction anglaise (dictionnaire de l'interface ou du cœur), avec les
//! mêmes paramètres `{…}` dans les deux langues.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

fn params(s: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = s;
    while let Some(a) = rest.find('{') {
        let after = &rest[a + 1..];
        if let Some(lit) = after.strip_prefix('{') {
            // {{champ}} : texte littéral
            rest = lit;
            continue;
        }
        match after.find('}') {
            Some(b) => {
                out.insert(after[..b].to_string());
                rest = &after[b + 1..];
            }
            None => break,
        }
    }
    out
}

fn sources(dir: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(std::fs::read_to_string(&p).unwrap());
        }
    }
}

/// Littéraux passés à `t("…")` / `tp("…", …)`.
fn literal_keys(src: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for pat in ["t(\"", "tp(\""] {
        let mut i = 0;
        while let Some(pos) = src[i..].find(pat) {
            let start = i + pos;
            let prev = src[..start].chars().last();
            i = start + pat.len();
            if prev.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let mut s = String::new();
            let mut chars = src[i..].char_indices();
            while let Some((_, c)) = chars.next() {
                match c {
                    '\\' => {
                        if let Some((_, n)) = chars.next() {
                            s.push(n);
                        }
                    }
                    '"' => break,
                    c => s.push(c),
                }
            }
            keys.push(s);
        }
    }
    keys
}

#[test]
fn textes_de_l_interface_traduits() {
    let mut dict: HashMap<String, String> = kabel_core::i18n::dictionary().iter().cloned().collect();
    for (k, v) in kabel_app::i18n::app_dictionary() {
        assert!(!v.trim().is_empty(), "traduction vide : {k}");
        assert_eq!(params(k), params(v), "paramètres différents : {k}");
        dict.insert(k.clone(), v.clone());
    }
    let mut srcs = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut srcs);
    let mut keys: BTreeSet<String> = srcs.iter().flat_map(|s| literal_keys(s)).collect();
    // libellés passés par variable : onglets, types d'éléments
    for k in ["Étiquette", "Lot", "Modèles", "Historique", "À propos", "Texte", "QR code", "Code-barres 128", "Ligne", "Cadre", "Icône", "Flèche"] {
        keys.insert(k.to_string());
    }
    let missing: Vec<&String> = keys.iter().filter(|k| !dict.contains_key(*k)).collect();
    assert!(missing.is_empty(), "textes sans traduction anglaise : {missing:#?}");
    assert!(keys.len() > 250, "extraction des textes : {} seulement", keys.len());
}
