// SPDX-License-Identifier: AGPL-3.0-or-later
//! Interopérabilité du format `.kbak` v1 avec l'implémentation Python de référence de la norme commune
//! (`ksocle/ksocle/appbackup.py`) : un fichier écrit par kabel est ouvert et vérifié par la référence, un fichier
//! écrit par la référence (tar au format PAX) est ouvert et vérifié par kabel, contenu identique dans les deux sens.
//!
//! Référence : variable `KBAK_REF` (chemin d'`appbackup.py`), sinon `../ksocle/ksocle/appbackup.py`, sinon
//! `../kbmc/kbmc/appbackup.py` (qui ne fait que réexporter `ksocle.appbackup`) à côté du dépôt. Il faut `python3`
//! avec le module `cryptography` et la commande `zstd` (ou le module `zstandard`). Si la référence, `ksocle` ou ces
//! outils manquent, le test le dit sur la sortie d'erreur (« test non exécuté » + raison) et ne vérifie rien.

use kabel_core::kbak::{self, Entry, Meta};
use std::path::{Path, PathBuf};
use std::process::Command;

const PHRASE: &str = "phrase de passe d'essai interop";
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn reference() -> Option<(PathBuf, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let helper = root.join("tools/kbak_interop.py");
    let r = std::env::var_os("KBAK_REF").map(PathBuf::from).unwrap_or_else(|| {
        let ksocle = root.join("../ksocle/ksocle/appbackup.py");
        if ksocle.is_file() { ksocle } else { root.join("../kbmc/kbmc/appbackup.py") }
    });
    if !r.is_file() {
        eprintln!("kbak_interop : référence absente ({}), test non exécuté (KBAK_REF=…)", r.display());
        return None;
    }
    let ok = Command::new("python3").args(["-c", "import cryptography"]).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        eprintln!("kbak_interop : python3 + cryptography absents, test non exécuté");
        return None;
    }
    // la référence importe ksocle : son absence est un manque de la machine de test, pas un défaut de l'appli
    let sonde = Command::new("python3").arg("-I").arg(&helper).args(["probe", r.to_str()?]).output().ok()?;
    if !sonde.status.success() {
        eprintln!("kbak_interop : référence {} non importable ({}), test non exécuté (KBAK_REF=…)", r.display(), String::from_utf8_lossy(&sonde.stderr).trim());
        return None;
    }
    Some((helper, r))
}

fn run(helper: &Path, args: &[&str], phrase: &str) -> Result<String, String> {
    let out = Command::new("python3").arg("-I").arg(helper).args(args).env("KBAK_PASSPHRASE", phrase).output().expect("python3");
    if out.status.success() { Ok(String::from_utf8(out.stdout).unwrap()) } else { Err(String::from_utf8_lossy(&out.stderr).into_owned()) }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kabel-kbak-interop-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn ecrit_par_kabel_lu_par_la_reference() {
    let Some((helper, r)) = reference() else { return };
    let t = tmp("a");
    let big: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
    let entries = vec![
        Entry::new("data/indexeddb/templates.json", br#"[{"key":"t1","value":{"name":"Mod\u00e8le"}}]"#.to_vec()),
        Entry::new("data/indexeddb/history.json", big.clone()),
        Entry::new("data/localstorage.json", br#"{"kabel.langue":"fr"}"#.to_vec()),
    ];
    let meta = Meta { app: "kabel".into(), version: VERSION.into(), created: "2026-12-26T10:00:00+01:00".into(), host: "poste01".into(), mtime: 1_798_275_600 };
    let f = kbak::create(&meta, PHRASE, &entries, [3; 16], [5; 12]).unwrap();
    let file = t.join("kabel.kbak");
    std::fs::write(&file, &f).unwrap();
    let out = t.join("extrait");
    let v = run(&helper, &["read", r.to_str().unwrap(), file.to_str().unwrap(), "-", out.to_str().unwrap()], PHRASE).unwrap();
    assert!(v.contains(r#""app": "kabel""#) && v.contains(r#""host": "poste01""#), "{v}");
    for e in &entries {
        assert_eq!(std::fs::read(out.join(e.path.strip_prefix("data/").unwrap())).unwrap(), e.data, "{}", e.path);
    }
    assert!(run(&helper, &["read", r.to_str().unwrap(), file.to_str().unwrap(), "-", t.join("x").to_str().unwrap()], "une autre phrase de passe").is_err());
    let _ = std::fs::remove_dir_all(&t);
}

#[test]
fn ecrit_par_la_reference_lu_par_kabel() {
    let Some((helper, r)) = reference() else { return };
    let t = tmp("b");
    let src = t.join("src");
    std::fs::create_dir_all(src.join("indexeddb")).unwrap();
    std::fs::write(src.join("indexeddb/templates.json"), b"[]").unwrap();
    std::fs::write(src.join("localstorage.json"), "{\"kabel.thème\":\"sombre\"}".as_bytes()).unwrap();
    std::fs::write(src.join("réglages é.json"), b"{}").unwrap();
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
    std::fs::write(src.join("indexeddb/history.json"), &big).unwrap();
    let file = t.join("ref.kbak");
    run(&helper, &["write", r.to_str().unwrap(), file.to_str().unwrap(), "kabel", VERSION, "poste02", "-", src.to_str().unwrap()], PHRASE).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let o = kbak::open(&bytes, PHRASE, "kabel", VERSION).unwrap();
    assert_eq!(o.header.host, "poste02");
    assert_eq!(o.entries.len(), 4);
    assert_eq!(o.entry("data/indexeddb/templates.json").unwrap().data, b"[]");
    assert_eq!(o.entry("data/indexeddb/history.json").unwrap().data, big);
    assert_eq!(o.entry("data/localstorage.json").unwrap().data, "{\"kabel.thème\":\"sombre\"}".as_bytes());
    assert_eq!(o.entry("data/réglages é.json").unwrap().data, b"{}");
    assert!(kbak::open(&bytes, "une autre phrase de passe", "kabel", VERSION).is_err());
    let _ = std::fs::remove_dir_all(&t);
}
