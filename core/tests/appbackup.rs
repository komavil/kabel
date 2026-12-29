// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sauvegarde de l'appli installée : écriture dans la destination, rétention, test de la destination, liste,
//! relecture et ouverture d'un fichier écrit, réglages, phrase de passe gardée.

use kabel_core::appbackup::{self, Config, Status};
use kabel_core::kbak::{self, Entry, Meta};
use std::path::PathBuf;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kabel-appbackup-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn file(day: u32) -> (String, Vec<u8>) {
    let created = format!("2026-12-{day:02}T02:00:00+01:00");
    let meta = Meta { app: "kabel".into(), version: "2.2.0".into(), created: created.clone(), host: "poste01".into(), mtime: 0 };
    let e = vec![Entry::new("data/localstorage.json", format!("{{\"kabel.langue\":\"fr\",\"j\":{day}}}").into_bytes())];
    let bytes = kbak::create(&meta, "phrase", &e, [day as u8; 16], [1; 12]).unwrap();
    (kbak::file_name("kabel", "poste01", &created, "2.2.0").unwrap(), bytes)
}

#[test]
fn ecriture_retention_liste_relecture() {
    let d = tmp("ret");
    // un fichier étranger et la sauvegarde d'un autre poste ne sont jamais supprimés
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("notes.txt"), b"x").unwrap();
    std::fs::write(d.join("kabel-autre-20261201-020000-v2.2.0.kbak"), b"KBAK1\n").unwrap();
    for day in 1..=5 {
        let (name, bytes) = file(day);
        let (p, removed) = appbackup::store(&d, &name, &bytes, "kabel", "poste01", 3).unwrap();
        assert!(p.is_file());
        assert_eq!(removed.len(), if day > 3 { 1 } else { 0 }, "jour {day}");
    }
    let l = appbackup::list(&d).unwrap();
    let ours: Vec<&str> = l.iter().filter(|x| x.host.as_deref() == Some("poste01")).map(|x| x.name.as_str()).collect();
    assert_eq!(ours, ["kabel-poste01-20261205-020000-v2.2.0.kbak", "kabel-poste01-20261204-020000-v2.2.0.kbak", "kabel-poste01-20261203-020000-v2.2.0.kbak"]);
    assert!(d.join("notes.txt").is_file());
    let autre = l.iter().find(|x| x.name.starts_with("kabel-autre")).unwrap();
    assert_eq!(autre.app, None, "en-tête tronqué : illisible, mais listé");
    // aucun fichier temporaire laissé
    assert!(!std::fs::read_dir(&d).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
    // relecture + ouverture complète
    let b = appbackup::read(&d, ours[0]).unwrap();
    let o = kbak::open(&b, "phrase", "kabel", "2.2.0").unwrap();
    assert_eq!(o.entries[0].data, b"{\"kabel.langue\":\"fr\",\"j\":5}");
    // noms piégés refusés
    assert!(appbackup::read(&d, "../x.kbak").is_err());
    assert!(appbackup::read(&d, "notes.txt").is_err());
    assert!(appbackup::store(&d, "a/b.kbak", b"x", "kabel", "poste01", 3).is_err());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn tester_la_destination() {
    let base = tmp("dest");
    let d = base.join("sous").join("dossier");
    appbackup::test_destination(&d, "abc").unwrap();
    assert!(d.is_dir());
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "fichier de test supprimé");
    assert!(appbackup::test_destination(std::path::Path::new(""), "abc").is_err());
    // destination impossible : un fichier à la place du dossier
    let f = tmp("dest-fichier");
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, b"x").unwrap();
    let e = appbackup::test_destination(&f.join("x"), "abc").unwrap_err();
    assert!(e.contains("création du dossier"), "{e}");
    std::fs::remove_file(&f).unwrap();
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn reglages_et_etat() {
    let d = tmp("cfg");
    let p = d.join(appbackup::CONFIG_FILE);
    assert_eq!(appbackup::load_json::<Config>(&p), Config::default());
    assert_eq!(Config::default().retention, 14);
    let c = Config { dir: "  \\\\nas\\kabel  ".into(), retention: 0, on_start: true, daily: true }.normalized();
    assert_eq!((c.dir.as_str(), c.retention), ("\\\\nas\\kabel", 1));
    appbackup::save_json(&p, &c).unwrap();
    assert_eq!(appbackup::load_json::<Config>(&p), c);
    // champ manquant (ancienne version) : valeur par défaut
    std::fs::write(&p, br#"{"dir":"/mnt/nas"}"#).unwrap();
    let c2: Config = appbackup::load_json(&p);
    assert_eq!((c2.dir.as_str(), c2.retention, c2.daily), ("/mnt/nas", 14, false));
    let s = Status { last_ok: Some("2026-12-26T02:00:00+01:00".into()), ..Default::default() };
    appbackup::save_json(&d.join(appbackup::STATUS_FILE), &s).unwrap();
    assert_eq!(appbackup::load_json::<Status>(&d.join(appbackup::STATUS_FILE)), s);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn phrase_gardee_chiffree() {
    let key = [42u8; 32];
    let sealed = appbackup::seal(&key, [3; 12], "ma phrase".as_bytes()).unwrap();
    assert!(!sealed.windows(9).any(|w| w == b"ma phrase"));
    assert_eq!(appbackup::unseal(&key, &sealed).unwrap(), b"ma phrase");
    assert!(appbackup::unseal(&[1; 32], &sealed).is_err());
    let d = tmp("secret");
    let p = d.join("k.bin");
    appbackup::write_private(&p, &key).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
    }
    std::fs::remove_dir_all(&d).unwrap();
}
