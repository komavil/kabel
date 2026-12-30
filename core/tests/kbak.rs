// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fichier de sauvegarde `.kbak` v1 : aller-retour, phrase fausse, fichier altéré, en-tête falsifié, contrôles
//! d'application et de version, rétention.

use kabel_core::kbak::{self, Entry, Error, Meta};

const SALT: [u8; 16] = [7; 16];
const NONCE: [u8; 12] = [9; 12];

fn meta(version: &str) -> Meta {
    Meta { app: "kabel".into(), version: version.into(), created: "2026-12-26T10:00:00+01:00".into(), host: "poste01".into(), mtime: 1_798_275_600 }
}

fn entries() -> Vec<Entry> {
    let big: String = (0..5000).map(|i| format!("{{\"id\":{i},\"t\":\"Gi1/0/{i}\"}},")).collect();
    vec![
        Entry::new("data/indexeddb/templates.json", br#"[{"key":"t1","value":{"id":"t1","name":"Mod\u00e8le"}}]"#.to_vec()),
        Entry::new("data/indexeddb/history.json", format!("[{big}0]").into_bytes()),
        Entry::new("data/localstorage.json", br#"{"kabel.langue":"en","kabel.theme":"sombre"}"#.to_vec()),
        Entry::new("data/empty.json", Vec::new()),
    ]
}

fn sample() -> Vec<u8> {
    kbak::create(&meta("2.2.0"), "phrase de passe très longue", &entries(), SALT, NONCE).unwrap()
}

#[test]
fn aller_retour_etat_identique() {
    let f = sample();
    assert!(f.starts_with(b"KBAK1\n{\"format\":1,\"generation\":1,\"app\":\"kabel\",\"version\":\"2.2.0\""));
    let line_end = 6 + f[6..].iter().position(|&b| b == b'\n').unwrap();
    let line = std::str::from_utf8(&f[6..line_end]).unwrap();
    assert!(line.contains(r#""kdf":{"name":"scrypt","log_n":15,"r":8,"p":1,"salt":""#), "{line}");
    assert!(line.contains(r#""cipher":{"name":"AES-256-GCM","nonce":""#), "{line}");
    let o = kbak::open(&f, "phrase de passe très longue", "kabel", "2.2.0").unwrap();
    assert_eq!(o.entries, entries());
    assert_eq!(o.manifest.files.len(), 4);
    assert_eq!(o.manifest.files[1].sha256, kbak::sha256_hex(&entries()[1].data));
    assert_eq!(o.header.host, "poste01");
    // version installée plus récente : accepté
    assert!(kbak::open(&f, "phrase de passe très longue", "kabel", "2.10.0").is_ok());
}

#[test]
fn mauvaise_phrase_refusee() {
    assert_eq!(kbak::open(&sample(), "autre phrase", "kabel", "2.2.0"), Err(Error::Decrypt));
    assert_eq!(kbak::open(&sample(), "", "kabel", "2.2.0"), Err(Error::EmptyPassphrase));
}

#[test]
fn fichier_altere_refuse() {
    let mut f = sample();
    let n = f.len();
    f[n - 40] ^= 0x01;
    assert_eq!(kbak::open(&f, "phrase de passe très longue", "kabel", "2.2.0"), Err(Error::Decrypt));
    let mut g = sample();
    g.truncate(n - 1);
    assert_eq!(kbak::open(&g, "phrase de passe très longue", "kabel", "2.2.0"), Err(Error::Decrypt));
}

/// Remplace `from` par `to` (même longueur) dans la ligne d'en-tête seulement.
fn falsify(f: &[u8], from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let end = 6 + f[6..].iter().position(|&b| b == b'\n').unwrap();
    let line = std::str::from_utf8(&f[..end]).unwrap();
    assert!(line.contains(from), "{from} absent de l'en-tête");
    let mut g = line.replacen(from, to, 1).into_bytes();
    g.extend_from_slice(&f[end..]);
    assert_eq!(g.len(), f.len());
    g
}

#[test]
fn en_tete_falsifie_refuse() {
    let f = sample();
    let p = "phrase de passe très longue";
    // hôte changé : l'AAD ne correspond plus
    assert_eq!(kbak::open(&falsify(&f, "poste01", "poste02"), p, "kabel", "2.2.0"), Err(Error::Decrypt));
    // version abaissée pour passer le contrôle de version : refusé aussi
    assert_eq!(kbak::open(&falsify(&f, "\"2.2.0\"", "\"2.1.0\""), p, "kabel", "2.2.0"), Err(Error::Decrypt));
    // date changée
    assert_eq!(kbak::open(&falsify(&f, "T10:00:00", "T11:00:00"), p, "kabel", "2.2.0"), Err(Error::Decrypt));
    // empreinte de l'archive changée
    let (h, _, _) = kbak::read_header(&f).unwrap();
    let mut other = h.sha256.clone().into_bytes();
    other[0] = if other[0] == b'0' { b'1' } else { b'0' };
    assert_eq!(kbak::open(&falsify(&f, &h.sha256, std::str::from_utf8(&other).unwrap()), p, "kabel", "2.2.0"), Err(Error::Decrypt));
    // paramètres scrypt affaiblis : refusés avant tout calcul
    assert!(matches!(kbak::open(&falsify(&f, "\"log_n\":15", "\"log_n\":10"), p, "kabel", "2.2.0"), Err(Error::BadHeader(_))));
    // magique absente
    assert_eq!(kbak::open(b"PK\x03\x04", "x", "kabel", "2.2.0"), Err(Error::NotKbak));
}

#[test]
fn appli_et_version_controlees() {
    let f = sample();
    assert!(matches!(kbak::open(&f, "phrase de passe très longue", "kconnect", "2.2.0"), Err(Error::WrongApp { .. })));
    assert!(matches!(kbak::open(&f, "phrase de passe très longue", "kabel", "2.1.9"), Err(Error::TooNew { .. })));
}

#[test]
fn en_tete_lisible_sans_phrase() {
    let f = sample();
    let (h, _, _) = kbak::read_header(&f).unwrap();
    assert_eq!((h.app.as_str(), h.version.as_str(), h.created.as_str()), ("kabel", "2.2.0", "2026-12-26T10:00:00+01:00"));
}

#[test]
fn retention() {
    let mut names: Vec<String> = (1..=20).map(|d| format!("kabel-poste01-202612{d:02}-020000-v2.2.0.kbak")).collect();
    names.push("kabel-autre-20261201-020000-v2.2.0.kbak".into());
    names.push("notes.txt".into());
    names.push("kabel-poste01-pas-une-date.kbak".into());
    let victims = kbak::retention_victims(&names, "kabel", "poste01", 14);
    assert_eq!(victims.len(), 6);
    for d in 1..=6 {
        assert!(victims.contains(&format!("kabel-poste01-202612{d:02}-020000-v2.2.0.kbak")));
    }
    assert!(!victims.iter().any(|v| v.contains("autre") || v == "notes.txt" || v.contains("pas-une-date")));
    // rétention minimale 1
    assert_eq!(kbak::retention_victims(&names, "kabel", "poste01", 0).len(), 19);
    // hôte réduit comme dans le nom de fichier
    assert_eq!(kbak::retention_victims(&names, "kabel", "POSTE01", 20).len(), 0);
}

#[test]
fn manifeste_et_empreintes() {
    let f = sample();
    let o = kbak::open(&f, "phrase de passe très longue", "kabel", "2.2.0").unwrap();
    for (info, e) in o.manifest.files.iter().zip(entries().iter()) {
        assert_eq!(info.path, e.path);
        assert_eq!(info.size, e.data.len() as u64);
        assert_eq!(info.sha256, kbak::sha256_hex(&e.data));
    }
    assert_eq!(kbak::sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    let (h, zst) = kbak::decrypt_archive(&f, "phrase de passe très longue").unwrap();
    assert_eq!(h.sha256, kbak::sha256_hex(&zst));
}

#[test]
fn fichier_lisible_par_tar_et_zstd_standard() {
    // l'archive en clair est un vrai tar.zst : relue par les outils système (zstd, tar) s'ils sont présents
    let f = sample();
    let (_, zst) = kbak::decrypt_archive(&f, "phrase de passe très longue").unwrap();
    let have = |c: &str| std::process::Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success());
    if !(have("zstd") && have("tar")) {
        eprintln!("zstd ou tar absent : contrôle par les outils système sauté");
        return;
    }
    let dir = std::env::temp_dir().join(format!("kbak-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.tar.zst"), &zst).unwrap();
    let st = std::process::Command::new("zstd").args(["-q", "-d", "-f", "a.tar.zst"]).current_dir(&dir).status().unwrap();
    assert!(st.success());
    let out = std::process::Command::new("tar").args(["-tvf", "a.tar"]).current_dir(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let list = String::from_utf8_lossy(&out.stdout);
    let names: Vec<&str> = list.lines().map(|l| l.rsplit(' ').next().unwrap()).collect();
    assert_eq!(names, ["manifest.json", "data/indexeddb/templates.json", "data/indexeddb/history.json", "data/localstorage.json", "data/empty.json"]);
    let st = std::process::Command::new("tar").args(["-xf", "a.tar"]).current_dir(&dir).status().unwrap();
    assert!(st.success());
    assert_eq!(std::fs::read(dir.join("data/localstorage.json")).unwrap(), entries()[2].data);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Remplace `a` par `b` (longueurs libres) dans la ligne d'en-tête.
fn header_edit(f: &[u8], a: &str, b: &str) -> Vec<u8> {
    let i = f.windows(a.len()).position(|w| w == a.as_bytes()).unwrap();
    [&f[..i], b.as_bytes(), &f[i + a.len()..]].concat()
}

/// `kabel-2.2.0.kbak` a été écrit par kabel 2.2.0 : les numéros sont repartis de 0.0.1-alpha, il doit rester lisible.
#[test]
fn sauvegarde_de_l_ancienne_numerotation() {
    let old = include_bytes!("fixtures/kbak/kabel-2.2.0.kbak");
    let o = kbak::open(old, "phrase d'essai", "kabel", env!("CARGO_PKG_VERSION")).unwrap();
    assert_eq!((o.header.generation, o.header.version.as_str()), (0, "2.2.0"));
    assert_eq!(kbak::open(old, "autre", "kabel", "0.0.2-alpha"), Err(Error::Decrypt));
    // même génération : ordre des versions ; en-tête authentifié : retirer le champ ne contourne rien
    let new = kbak::create(&meta("0.0.9"), "p", &entries(), SALT, NONCE).unwrap();
    assert!(matches!(kbak::open(&new, "p", "kabel", "0.0.2-alpha"), Err(Error::TooNew { .. })));
    assert_eq!(kbak::open(&header_edit(&new, "\"generation\":1,", ""), "p", "kabel", "0.0.2-alpha"), Err(Error::Decrypt));
    for g in ["2", "-1", "true", "1.5"] {
        let f = header_edit(&new, "\"generation\":1", &format!("\"generation\":{g}"));
        assert!(matches!(kbak::open(&f, "p", "kabel", "0.0.9"), Err(Error::BadHeader(_))), "{g}");
    }
}
