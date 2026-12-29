// SPDX-License-Identifier: AGPL-3.0-or-later
//! Portage de `tests/series.test.ts`.

use kabel_core::series::*;
use kabel_core::Values;

fn tok(start: usize, end: usize, value: &str, kind: TokenKind) -> Token {
    Token { start, end, value: value.into(), kind }
}

fn vals(pairs: &[(&str, &str)]) -> Values {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn token_at_chiffres() {
    assert_eq!(token_at("Gi1/0/12", 7), Some(tok(6, 8, "12", TokenKind::Digits)));
    assert_eq!(token_at("Gi1/0/12", 8), Some(tok(6, 8, "12", TokenKind::Digits)));
    assert_eq!(token_at("Gi1/0/12", 6).unwrap().value, "12");
    assert_eq!(token_at("srv-app-01a", 9).unwrap().value, "01");
}

#[test]
fn token_at_lettre_seule() {
    assert_eq!(token_at("srv-app-01a", 11), Some(tok(10, 11, "a", TokenKind::Lower)));
    assert_eq!(token_at("voie-B", 6), Some(tok(5, 6, "B", TokenKind::Upper)));
    assert_eq!(token_at("srv-app-01a", 1), None);
    assert_eq!(token_at("", 0), None);
}

#[test]
fn token_series_chiffres() {
    assert_eq!(token_series(&tok(0, 2, "01", TokenKind::Digits), "04").unwrap(), ["01", "02", "03", "04"]);
    assert_eq!(token_series(&tok(0, 2, "01", TokenKind::Digits), "24").unwrap().len(), 24);
    assert_eq!(token_series(&tok(0, 1, "3", TokenKind::Digits), "1").unwrap(), ["3", "2", "1"]);
}

#[test]
fn token_series_lettres() {
    assert_eq!(token_series(&tok(0, 1, "a", TokenKind::Lower), "d").unwrap(), ["a", "b", "c", "d"]);
    assert_eq!(token_series(&tok(0, 1, "A", TokenKind::Upper), "C").unwrap(), ["A", "B", "C"]);
    assert!(token_series(&tok(0, 1, "a", TokenKind::Lower), "D").is_err());
    assert!(token_series(&tok(0, 1, "1", TokenKind::Digits), "x").is_err());
}

#[test]
fn garde_fou_1000() {
    let e = token_series(&tok(0, 1, "1", TokenKind::Digits), "5000").unwrap_err();
    assert!(e.text(kabel_core::Lang::Fr).contains("trop longue"));
}

#[test]
fn increment_text_exemples() {
    assert_eq!(increment_text("Gi1/0/12", &token_at("Gi1/0/12", 8).unwrap(), "14").unwrap(), ["Gi1/0/12", "Gi1/0/13", "Gi1/0/14"]);
    assert_eq!(
        increment_text("srv-app-01a", &token_at("srv-app-01a", 11).unwrap(), "c").unwrap(),
        ["srv-app-01a", "srv-app-01b", "srv-app-01c"]
    );
}

#[test]
fn increment_rows_seul_le_champ_change() {
    let rows = increment_rows(&vals(&[("switch", "sw-core-01"), ("port", "Gi1/0/1")]), "port", &token_at("Gi1/0/1", 7).unwrap(), "48").unwrap();
    assert_eq!(rows.len(), 48);
    assert_eq!(rows[47], vals(&[("switch", "sw-core-01"), ("port", "Gi1/0/48")]));
}

#[test]
fn positions_utf16() {
    // « é » = 1 unité UTF-16 ; « 😀 » = 2 unités UTF-16 mais 1 caractère
    assert_eq!(utf16_to_char_index("é1", 2), 2);
    assert_eq!(utf16_to_char_index("😀12", 4), 3);
    assert_eq!(token_at("😀12", utf16_to_char_index("😀12", 4)).unwrap().value, "12");
}

#[test]
fn expand_range_exemples() {
    assert_eq!(expand_range("Gi1/0/1-48").unwrap().unwrap().len(), 48);
    assert_eq!(expand_range("Gi1/0/1-48").unwrap().unwrap()[47], "Gi1/0/48");
    assert_eq!(expand_range("01-03").unwrap().unwrap(), ["01", "02", "03"]);
    assert_eq!(expand_range("srv-app-01a-c").unwrap().unwrap(), ["srv-app-01a", "srv-app-01b", "srv-app-01c"]);
    assert_eq!(expand_range("sw-core-01").unwrap(), None);
    assert_eq!(expand_range("srv-app-01a").unwrap(), None);
    assert!(expand_range("1-48000").is_err());
}

#[test]
fn sequence_numerotation() {
    assert_eq!(sequence("cable-{n:3}", 1.0, 3.0).unwrap(), ["cable-001", "cable-002", "cable-003"]);
    assert_eq!(sequence("c{n}", 9.0, 2.0).unwrap(), ["c9", "c10"]);
    assert!(sequence("cable", 1.0, 2.0).is_err());
}

#[test]
fn parse_csv_separateurs_guillemets() {
    assert_eq!(parse_csv("a;b\n\"x;1\";\"dit \"\"oui\"\"\"\n\n"), vec![vec!["a", "b"], vec!["x;1", "dit \"oui\""]]);
    assert_eq!(parse_csv("a,b\r\n1,2"), vec![vec!["a", "b"], vec!["1", "2"]]);
    assert_eq!(parse_csv("a\tb\n1\t2"), vec![vec!["a", "b"], vec!["1", "2"]]);
}

#[test]
fn build_batch_entetes_plages_numerotation() {
    let keys = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let r = build_batch(
        "switch;port;id\nsw-01;Gi1/0/1-3;cable-{n:3}\nsw-02;Te1/1/1;x",
        &BatchOptions { keys: keys(&["switch", "port", "id"]), header: true, expand: true, base: None },
    )
    .unwrap();
    assert_eq!(r.rows.iter().map(|x| x["port"].as_str()).collect::<Vec<_>>(), ["Gi1/0/1", "Gi1/0/2", "Gi1/0/3", "Te1/1/1"]);
    assert_eq!(r.rows.iter().map(|x| x["id"].as_str()).collect::<Vec<_>>(), ["cable-001", "cable-002", "cable-003", "x"]);
    let s = build_batch("srv-app-01a\nsrv-app-01b", &BatchOptions { keys: keys(&["hostname"]), header: false, expand: false, base: None }).unwrap();
    assert_eq!(s.rows, vec![vals(&[("hostname", "srv-app-01a")]), vals(&[("hostname", "srv-app-01b")])]);
}
