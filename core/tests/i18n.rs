// SPDX-License-Identifier: AGPL-3.0-or-later
//! Portage de `tests/i18n.test.ts` : chaque chaîne traduisible du crate a sa traduction anglaise avec les mêmes
//! paramètres, et le dictionnaire est celui de `src/i18n.ts` (plus les entrées propres à kabel-core).

use kabel_core::fields::example_values;
use kabel_core::i18n::{dictionary, format, tr, translate, Lang};
use kabel_core::icons::{icon_def, icon_label, ICON_NAMES};
use kabel_core::render::render_label;
use kabel_core::templates::builtin_templates;
use regex::Regex;
use std::collections::BTreeSet;
use std::path::Path;

fn walk(d: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(d).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Clés : chaînes littérales passées à `Msg::new(…)`, `t(…)` (modèles fournis) et `translate(lang, …)`.
fn source_keys() -> BTreeSet<String> {
    let re = Regex::new(r#"(?:Msg::new\(|\bt\(|translate\(\w+(?:::\w+)?,)\s*"((?:[^"\\]|\\.)*)""#).unwrap();
    let mut files = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    // continuation de ligne Rust : « \ » + saut de ligne + indentation
    let cont = Regex::new(r"\\\n\s*").unwrap();
    let mut out = BTreeSet::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        for c in re.captures_iter(&text) {
            let lit = cont.replace_all(&c[1], "");
            out.insert(serde_json::from_str::<String>(&format!("\"{lit}\"")).unwrap());
        }
    }
    out
}

fn params(s: &str) -> Vec<String> {
    let mut v: Vec<String> = Regex::new(r"\{(\w+)\}").unwrap().captures_iter(s).map(|c| c[1].to_string()).collect();
    v.sort();
    v
}

/// Chaînes sans traduction voulue (identiques dans les deux langues) : noms techniques.
const SAME: [&str; 3] = ["VLAN", "PDU", "Port"];

#[test]
fn chaque_chaine_a_une_entree_anglaise() {
    let keys = source_keys();
    assert!(keys.len() > 50, "{}", keys.len());
    let dict: BTreeSet<&str> = dictionary().iter().map(|(fr, _)| fr.as_str()).collect();
    let missing: Vec<&String> = keys.iter().filter(|k| !dict.contains(k.as_str()) && !SAME.contains(&k.as_str())).collect();
    assert!(missing.is_empty(), "{missing:#?}");
    for name in ICON_NAMES {
        let fr = icon_def(name).label;
        assert!(dict.contains(fr), "icône {fr}");
        assert!(!icon_label(name, Lang::En).is_empty());
    }
}

#[test]
fn memes_parametres() {
    // « {{champ}} » n'est pas un paramètre mais l'exemple montré à l'utilisateur : traduit en « {{field}} »
    let bad: Vec<_> = dictionary().iter().filter(|(fr, en)| params(&fr.replace("{{champ}}", "{{field}}")) != params(en)).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn dictionnaire_identique_au_typescript() {
    let ts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/i18n.ts");
    let Ok(text) = std::fs::read_to_string(&ts) else {
        // crate isolé du dépôt : rien à comparer
        return;
    };
    let body = text.split("export const EN").nth(1).unwrap();
    let line = Regex::new(r#"(?m)^\s*("(?:[^"\\]|\\.)*")\s*:\s*("(?:[^"\\]|\\.)*"),?\s*$"#).unwrap();
    let ts_pairs: Vec<(String, String)> =
        line.captures_iter(body).map(|c| (serde_json::from_str(&c[1]).unwrap(), serde_json::from_str(&c[2]).unwrap())).collect();
    assert_eq!(ts_pairs.len(), 264);
    let ours = dictionary();
    for (fr, en) in &ts_pairs {
        assert_eq!(translate(Lang::En, fr), en.as_str(), "« {fr} »");
    }
    // entrées propres à kabel-core (U11, Code128) en plus du TypeScript
    assert_eq!(ours.len(), ts_pairs.len() + 6);
}

#[test]
fn francais_par_defaut_parametres_remplaces() {
    assert_eq!(tr(Lang::Fr, "Densité {n}", &[("n", "2".into())]), "Densité 2");
    assert_eq!(tr(Lang::En, "Densité {n}", &[("n", "2".into())]), "Density 2");
    assert_eq!(format("{n} / {n:3}", &[("nom", "x".into())]), "{n} / {n:3}");
}

#[test]
fn modeles_fournis_en_anglais_sans_avertissement() {
    let list = builtin_templates(Lang::En);
    assert_eq!(list[0].name, "Server");
    for t in &list {
        assert!(render_label(t, &example_values(t)).warnings.is_empty(), "{}", t.name);
    }
}

#[test]
fn langue_du_navigateur() {
    assert_eq!(Lang::detect(Some("en"), "fr-BE"), Lang::En);
    assert_eq!(Lang::detect(None, "fr-BE"), Lang::Fr);
    assert_eq!(Lang::detect(None, "de-DE"), Lang::En);
}
