// SPDX-License-Identifier: AGPL-3.0-or-later
//! Champs `{{clé}}` des modèles (portage de `src/fields.ts`).

use crate::types::{LabelElement, Template, Values};

/// Caractère autorisé dans une clé : `[A-Za-z0-9_.-]`.
fn key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-'
}

/// Occurrences de `\{\{\s*([A-Za-z0-9_.-]+)\s*\}\}` : (début, fin, clé), en octets, comme `String.replace` global.
fn field_marks(text: &str) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(off) = text[i..].find("{{") {
        let start = i + off;
        if let Some((end, key)) = match_at(text, start) {
            out.push((start, end, key));
            i = end;
        } else {
            i = start + 1;
        }
    }
    out
}

fn match_at(text: &str, start: usize) -> Option<(usize, &str)> {
    let rest = &text[start + 2..];
    let ws1 = rest.len() - rest.trim_start().len();
    let after_ws = &rest[ws1..];
    let key_len: usize = after_ws.chars().take_while(|c| key_char(*c)).map(char::len_utf8).sum();
    if key_len == 0 {
        return None;
    }
    let key = &after_ws[..key_len];
    let tail = &after_ws[key_len..];
    let ws2 = tail.len() - tail.trim_start().len();
    if !tail[ws2..].starts_with("}}") {
        return None;
    }
    Some((start + 2 + ws1 + key_len + ws2 + 2, key))
}

/// Remplace les `{{champ}}` par leur valeur (champ inconnu = vide).
pub fn substitute(text: &str, values: &Values) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (s, e, k) in field_marks(text) {
        out.push_str(&text[last..s]);
        if let Some(v) = values.get(k) {
            out.push_str(v);
        }
        last = e;
    }
    out.push_str(&text[last..]);
    out
}

/// Clés `{{champ}}` présentes dans un texte, dans l'ordre d'apparition, sans doublon.
pub fn field_keys(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, _, k) in field_marks(text) {
        if !out.iter().any(|x| x == k) {
            out.push(k.to_string());
        }
    }
    out
}

/// Vrai si le texte contient des champs et qu'ils sont tous vides : l'élément n'est alors pas dessiné.
pub fn all_fields_empty(text: &str, values: &Values) -> bool {
    let keys = field_keys(text);
    !keys.is_empty() && keys.iter().all(|k| values.get(k).is_none_or(|v| v.trim().is_empty()))
}

/// Textes d'un élément susceptibles de contenir des champs.
pub fn element_texts(el: &LabelElement) -> Vec<&str> {
    match el {
        LabelElement::Text(e) => vec![e.text.as_str()],
        LabelElement::Qr(e) => vec![e.value.as_str()],
        LabelElement::Barcode(e) => vec![e.value.as_str()],
        _ => Vec::new(),
    }
}

/// Champs utilisés par les éléments d'un modèle (ordre d'apparition).
pub fn template_keys(t: &Template) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for el in &t.elements {
        for s in element_texts(el) {
            for k in field_keys(s) {
                if !out.contains(&k) {
                    out.push(k);
                }
            }
        }
    }
    out
}

/// Aligne la liste `fields` du modèle sur les `{{champ}}` réellement utilisés (garde libellés et exemples existants).
pub fn sync_fields(mut t: Template) -> Template {
    let keys = template_keys(&t);
    let fields = keys
        .into_iter()
        .map(|k| {
            t.fields
                .iter()
                .find(|f| f.key == k)
                .cloned()
                .unwrap_or_else(|| crate::types::FieldDef { label: k.clone(), key: k, example: None })
        })
        .collect();
    t.fields = fields;
    t
}

/// Valeurs d'exemple d'un modèle (aperçu).
pub fn example_values(t: &Template) -> Values {
    t.fields.iter().map(|f| (f.key.clone(), f.example.clone().unwrap_or_default())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(pairs: &[(&str, &str)]) -> Values {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn remplacement() {
        let vals = v(&[("a", "1"), ("b.c", "2")]);
        assert_eq!(substitute("x{{a}}y{{ b.c }}z{{inconnu}}", &vals), "x1y2z");
        assert_eq!(substitute("{{{a}}}", &vals), "{1}");
        assert_eq!(substitute("{{ a b }}{{}}", &vals), "{{ a b }}{{}}");
        assert_eq!(field_keys("{{a}} {{b}} {{a}}"), vec!["a", "b"]);
        assert!(all_fields_empty("S/N {{s}}", &v(&[("s", "  ")])));
        assert!(!all_fields_empty("texte fixe", &Values::new()));
    }
}
