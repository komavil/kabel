// SPDX-License-Identifier: AGPL-3.0-or-later
//! Séries et lots (portage de `src/series.ts`) : incrémentation d'un chiffre / d'une lettre, plages
//! (`Gi1/0/1-48`), numérotation (`cable-{n:3}`), lecture CSV / lignes collées.
//!
//! Positions (`caret`, `start`, `end`) en **caractères** (points de code), pas en unités UTF-16 comme en
//! JavaScript : identiques pour du texte ASCII ; l'interface convertit avec [`utf16_to_char_index`] sinon.

use crate::i18n::Msg;
use crate::types::Values;

/// Nombre maximal d'étiquettes générées d'un coup (garde-fou contre une faute de frappe : 1-48000).
pub const MAX_SERIES: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Digits,
    Lower,
    Upper,
}

/// Élément incrémentable : positions en caractères, valeur, nature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub value: String,
    pub kind: TokenKind,
}

/// Position UTF-16 (`selectionStart` d'un champ de saisie) → position en caractères.
pub fn utf16_to_char_index(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.chars().enumerate() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16();
    }
    text.chars().count()
}

fn is_digit(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_digit())
}
fn is_letter(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphabetic())
}

/// Élément incrémentable sous le curseur : suite de chiffres (« 12 » de Gi1/0/12, « 01 » de srv-app-01a) ou lettre
/// seule, c'est-à-dire non collée à une autre lettre (« a » de srv-app-01a, « B » de voie-B). `caret` = position du
/// curseur (entre deux caractères) ; le caractère juste avant ou juste après compte.
pub fn token_at(text: &str, caret: usize) -> Option<Token> {
    let t: Vec<char> = text.chars().collect();
    let at = |i: isize| -> Option<char> { (i >= 0).then(|| t.get(i as usize).copied()).flatten() };
    for pos in [caret as isize, caret as isize - 1] {
        if pos < 0 || pos as usize >= t.len() {
            continue;
        }
        let c = at(pos);
        if is_digit(c) {
            let (mut s, mut e) = (pos as usize, pos as usize + 1);
            while s > 0 && is_digit(Some(t[s - 1])) {
                s -= 1;
            }
            while e < t.len() && is_digit(Some(t[e])) {
                e += 1;
            }
            return Some(Token { start: s, end: e, value: t[s..e].iter().collect(), kind: TokenKind::Digits });
        }
        if is_letter(c) && !is_letter(at(pos - 1)) && !is_letter(at(pos + 1)) {
            let c = c.unwrap_or_default();
            let kind = if c.is_ascii_lowercase() { TokenKind::Lower } else { TokenKind::Upper };
            return Some(Token { start: pos as usize, end: pos as usize + 1, value: c.to_string(), kind });
        }
    }
    None
}

/// `"0042".padStart(width, "0")` sur l'écriture décimale.
fn pad_start(s: String, width: usize) -> String {
    let len = s.chars().count();
    if len >= width {
        s
    } else {
        "0".repeat(width - len) + &s
    }
}

/// Valeurs successives du jeton jusqu'à `to` inclus (croissant ou décroissant). Zéros de tête conservés.
pub fn token_series(token: &Token, to: &str) -> Result<Vec<String>, Msg> {
    let target = to.trim();
    if token.kind == TokenKind::Digits {
        if target.is_empty() || !target.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Msg::new("La valeur de fin doit être un nombre."));
        }
        let fa: f64 = token.value.parse().unwrap_or(0.0);
        let fb: f64 = target.parse().unwrap_or(0.0);
        let count = (fb - fa).abs() + 1.0;
        if count > MAX_SERIES as f64 {
            return Err(Msg::new("Série trop longue ({n} étiquettes, maximum {max}).").with("n", count).with("max", MAX_SERIES));
        }
        // Moins de 1000 valeurs : les deux bornes tiennent dans un u128 sauf nombres de plus de 38 chiffres.
        let (Ok(a), Ok(b)) = (token.value.parse::<u128>(), target.parse::<u128>()) else {
            return Err(Msg::new("La valeur de fin doit être un nombre."));
        };
        let width = token.value.chars().count();
        let out = if b >= a { (a..=b).collect::<Vec<_>>() } else { (b..=a).rev().collect() };
        return Ok(out.into_iter().map(|n| pad_start(n.to_string(), width)).collect());
    }
    let mut tc = target.chars();
    let (first, more) = (tc.next(), tc.next().is_some());
    let ok = match (token.kind, first) {
        (TokenKind::Lower, Some(c)) => c.is_ascii_lowercase() && !more,
        (TokenKind::Upper, Some(c)) => c.is_ascii_uppercase() && !more,
        _ => false,
    };
    if !ok {
        return Err(Msg::new(if token.kind == TokenKind::Lower {
            "La valeur de fin doit être une lettre minuscule (a à z)."
        } else {
            "La valeur de fin doit être une lettre majuscule (A à Z)."
        }));
    }
    let a = token.value.chars().next().unwrap_or('a') as u8;
    let b = first.unwrap_or('a') as u8;
    let out: Vec<u8> = if b >= a { (a..=b).collect() } else { (b..=a).rev().collect() };
    Ok(out.into_iter().map(|c| (c as char).to_string()).collect())
}

/// Textes de la série : le jeton remplacé par chaque valeur (« Gi1/0/12 » jusqu'à 14 → Gi1/0/12, 13, 14).
pub fn increment_text(text: &str, token: &Token, to: &str) -> Result<Vec<String>, Msg> {
    let chars: Vec<char> = text.chars().collect();
    let start = token.start.min(chars.len());
    let end = token.end.min(chars.len()).max(start);
    let before: String = chars[..start].iter().collect();
    let after: String = chars[end..].iter().collect();
    Ok(token_series(token, to)?.into_iter().map(|v| format!("{before}{v}{after}")).collect())
}

/// Lignes du lot : une copie des valeurs par élément de la série, seul le champ `key` change.
pub fn increment_rows(values: &Values, key: &str, token: &Token, to: &str) -> Result<Vec<Values>, Msg> {
    let text = values.get(key).cloned().unwrap_or_default();
    Ok(increment_text(&text, token, to)?
        .into_iter()
        .map(|v| {
            let mut r = values.clone();
            r.insert(key.to_string(), v);
            r
        })
        .collect())
}

/// Plage en fin de valeur : « Gi1/0/1-48 », « 01-24 », « srv-app-01a-d ». `None` si la valeur n'est pas une plage.
/// Chiffres : zéros de tête de la borne de départ conservés. Lettres : une lettre seule de chaque côté du tiret.
/// Erreur (comme l'exception du TypeScript) si la plage dépasse [`MAX_SERIES`].
pub fn expand_range(cell: &str) -> Result<Option<Vec<String>>, Msg> {
    let c: Vec<char> = cell.chars().collect();
    // ^(.*?)(\d+)-(\d+)$ : chiffres de fin, tiret, chiffres juste avant (le plus de chiffres possible).
    let mut e = c.len();
    while e > 0 && c[e - 1].is_ascii_digit() {
        e -= 1;
    }
    if e < c.len() && e > 0 && c[e - 1] == '-' {
        let dash = e - 1;
        let mut s = dash;
        while s > 0 && c[s - 1].is_ascii_digit() {
            s -= 1;
        }
        if s < dash && (s == 0 || !c[s - 1].is_ascii_digit()) {
            let prefix: String = c[..s].iter().collect();
            let d2: String = c[s..dash].iter().collect();
            let d3: String = c[dash + 1..].iter().collect();
            let same = match (d2.parse::<f64>(), d3.parse::<f64>()) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            };
            if same {
                return Ok(None);
            }
            let tok = Token { start: s, end: dash, value: d2, kind: TokenKind::Digits };
            return token_series(&tok, &d3).map(|l| Some(l.into_iter().map(|v| format!("{prefix}{v}")).collect()));
        }
    }
    // ^(.*?)([A-Za-z])-([A-Za-z])$
    let n = c.len();
    if n >= 3 && c[n - 1].is_ascii_alphabetic() && c[n - 2] == '-' && c[n - 3].is_ascii_alphabetic() {
        let (l2, l3) = (c[n - 3], c[n - 1]);
        let prefix_ok = n == 3 || !c[n - 4].is_ascii_alphabetic();
        if prefix_ok && l2 != l3 && l2.is_ascii_lowercase() == l3.is_ascii_lowercase() {
            let prefix: String = c[..n - 3].iter().collect();
            let kind = if l2.is_ascii_lowercase() { TokenKind::Lower } else { TokenKind::Upper };
            let tok = Token { start: n - 3, end: n - 2, value: l2.to_string(), kind };
            return token_series(&tok, &l3.to_string()).map(|l| Some(l.into_iter().map(|v| format!("{prefix}{v}")).collect()));
        }
    }
    Ok(None)
}

/// Largeur maximale acceptée dans `{n:W}` (garde-fou mémoire ; le TypeScript n'en avait pas).
pub const MAX_PAD: usize = 1000;

/// Numérotation : `{n}` = numéro, `{n:3}` = numéro sur 3 chiffres (cable-{n:3} → cable-001).
pub fn format_sequence(pattern: &str, n: i64) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(i) = rest.find("{n") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        if let Some(tail) = after.strip_prefix('}') {
            out.push_str(&n.to_string());
            rest = tail;
            continue;
        }
        if let Some(w) = after.strip_prefix(':') {
            let digits = w.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && w.as_bytes().get(digits) == Some(&b'}') {
                let width = w[..digits].parse::<usize>().unwrap_or(MAX_PAD).min(MAX_PAD);
                out.push_str(&pad_start(n.to_string(), width));
                rest = &w[digits + 1..];
                continue;
            }
        }
        out.push_str("{n");
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Le motif contient `{n}` ou `{n:W}` (le remplacement le modifie forcément).
fn has_sequence_mark(pattern: &str) -> bool {
    format_sequence(pattern, 0) != pattern
}

/// Suite numérotée : `count` valeurs à partir de `start` (nombres entiers, comme `Number.isInteger`).
pub fn sequence(pattern: &str, start: f64, count: f64) -> Result<Vec<String>, Msg> {
    if start.fract() != 0.0 || !start.is_finite() || count.fract() != 0.0 || !count.is_finite() || count < 1.0 {
        return Err(Msg::new("Début et nombre doivent être des entiers, nombre ≥ 1."));
    }
    if count > MAX_SERIES as f64 {
        return Err(Msg::new("Maximum {max} étiquettes.").with("max", MAX_SERIES));
    }
    if !has_sequence_mark(pattern) {
        return Err(Msg::new("Le motif doit contenir {n} ou {n:3}."));
    }
    let s = start as i64;
    Ok((0..count as i64).map(|i| format_sequence(pattern, s + i)).collect())
}

/// Lecture CSV : séparateur détecté (; , ou tabulation), guillemets "…" et "" gérés, lignes vides ignorées.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let src = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = src.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut delim = ';';
    let mut best = 0;
    for d in [';', ',', '\t'] {
        let n = first.matches(d).count();
        if n > best {
            best = n;
            delim = d;
        }
    }
    let chars: Vec<char> = src.chars().collect();
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let flush = |row: &mut Vec<String>, rows: &mut Vec<Vec<String>>| {
        if row.iter().any(|x| !x.trim().is_empty()) {
            rows.push(row.iter().map(|x| x.trim().to_string()).collect());
        }
        row.clear();
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if quoted {
            if c == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == delim {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut cell));
            flush(&mut row, &mut rows);
        } else {
            cell.push(c);
        }
        i += 1;
    }
    row.push(cell);
    flush(&mut row, &mut rows);
    rows
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatchOptions {
    /// Champs du modèle, dans l'ordre (colonnes sans en-tête).
    pub keys: Vec<String>,
    /// Première ligne = noms des champs.
    pub header: bool,
    /// Développer les plages (Gi1/0/1-48 → 48 étiquettes).
    pub expand: bool,
    /// Valeurs communes (champs absents du CSV).
    pub base: Option<Values>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatchResult {
    pub rows: Vec<Values>,
    pub warnings: Vec<Msg>,
}

/// CSV / lignes collées → une étiquette par ligne (plus les plages développées). `{n}` et `{n:3}` = numéro d'étiquette.
/// Erreur si une plage dépasse [`MAX_SERIES`] (exception de `expandRange` en TypeScript).
pub fn build_batch(text: &str, opt: &BatchOptions) -> Result<BatchResult, Msg> {
    let table = parse_csv(text);
    let mut warnings = Vec::new();
    if table.is_empty() {
        return Ok(BatchResult { rows: Vec::new(), warnings: vec![Msg::new("Aucune ligne.")] });
    }
    let mut cols: Vec<String> = opt.keys.clone();
    let mut data: &[Vec<String>] = &table;
    if opt.header {
        cols = table[0].iter().map(|h| h.trim().to_string()).collect();
        data = &table[1..];
        let unknown: Vec<&str> = cols.iter().filter(|c| !c.is_empty() && !opt.keys.contains(c)).map(String::as_str).collect();
        if !unknown.is_empty() {
            warnings.push(Msg::new("Colonnes ignorées (pas dans le modèle) : {liste}.").with("liste", unknown.join(", ")));
        }
    } else if table.iter().any(|r| r.len() > opt.keys.len()) {
        warnings.push(Msg::new("Certaines lignes ont plus de {n} colonne(s) : le surplus est ignoré.").with("n", opt.keys.len()));
    }
    let mut rows: Vec<Values> = Vec::new();
    for (li, r) in data.iter().enumerate() {
        let mut v: Values = opt.base.clone().unwrap_or_default();
        for (i, c) in cols.iter().enumerate() {
            if !c.is_empty() && opt.keys.contains(c) {
                if let Some(cell) = r.get(i) {
                    v.insert(c.clone(), cell.clone());
                }
            }
        }
        let mut expanded = vec![v.clone()];
        if opt.expand {
            let mut ranges: Vec<(&String, Vec<String>)> = Vec::new();
            for k in &opt.keys {
                if let Some(l) = expand_range(v.get(k).map(String::as_str).unwrap_or(""))? {
                    ranges.push((k, l));
                }
            }
            if let Some((_, first)) = ranges.first() {
                let len = first.len();
                if ranges.iter().any(|(_, l)| l.len() != len) {
                    let detail: Vec<String> = ranges.iter().map(|(k, l)| format!("{k}={}", l.len())).collect();
                    warnings.push(
                        Msg::new("Ligne {l} : plages de longueurs différentes ({detail}), ligne ignorée.")
                            .with("l", li + 1 + usize::from(opt.header))
                            .with("detail", detail.join(", ")),
                    );
                    continue;
                }
                expanded = (0..len)
                    .map(|i| {
                        let mut o = v.clone();
                        for (k, list) in &ranges {
                            o.insert((*k).clone(), list[i].clone());
                        }
                        o
                    })
                    .collect();
            }
        }
        rows.extend(expanded);
    }
    if rows.len() > MAX_SERIES {
        warnings.push(Msg::new("{n} étiquettes : limité aux {max} premières.").with("n", rows.len()).with("max", MAX_SERIES));
        rows.truncate(MAX_SERIES);
    }
    for (i, r) in rows.iter_mut().enumerate() {
        for val in r.values_mut() {
            *val = format_sequence(val, i as i64 + 1);
        }
    }
    Ok(BatchResult { rows, warnings })
}
