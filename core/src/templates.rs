// SPDX-License-Identifier: AGPL-3.0-or-later
//! Modèles fournis (libellés dans la langue de l'interface), import/export JSON et validation
//! (portage de `src/templates.ts`).

use crate::fields::sync_fields;
use crate::formats::{format_size, validate_size};
use crate::i18n::{translate, Lang, Msg};
use crate::icons::ICON_NAMES;
use crate::types::*;
use serde_json::Value;

/// Générateur d'identifiants de modèle (l'appelant fournit l'aléa : `crypto.randomUUID()` dans le navigateur).
pub type IdGen<'a> = &'a mut dyn FnMut() -> String;

/// Identifiant au format UUID v4 à partir de 16 octets aléatoires fournis par l'appelant.
pub fn uuid_v4(mut b: [u8; 16]) -> String {
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: Vec<String> = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", h[0..4].concat(), h[4..6].concat(), h[6..8].concat(), h[8..10].concat(), h[10..16].concat())
}

fn field(key: &str, label: &str, example: &str) -> FieldDef {
    FieldDef { key: key.into(), label: label.into(), example: Some(example.into()) }
}

#[allow(clippy::too_many_arguments)]
fn text(id: &str, x: f64, y: f64, w: f64, h: f64, t: &str, align: Align, bold: bool) -> LabelElement {
    LabelElement::Text(TextElement { id: id.into(), zone: None, x, y, w, h, text: t.into(), align, bold, invert: None, max_size: None, group: None })
}

fn grouped(e: LabelElement, g: &str) -> LabelElement {
    match e {
        LabelElement::Text(t) => LabelElement::Text(TextElement { group: Some(g.into()), ..t }),
        other => other,
    }
}

fn inverted(e: LabelElement) -> LabelElement {
    match e {
        LabelElement::Text(t) => LabelElement::Text(TextElement { invert: Some(true), ..t }),
        other => other,
    }
}

fn template(id: &str, name: &str, description: &str, size: &str, fields: Vec<FieldDef>, elements: Vec<LabelElement>) -> Template {
    Template {
        schema: SCHEMA.into(),
        id: id.into(),
        name: name.into(),
        description: Some(description.into()),
        builtin: Some(true),
        size: format_size(size).expect("format préréglé"),
        fields,
        elements,
    }
}

/// Modèles fournis, libellés dans la langue voulue.
///
/// Écart avec le TypeScript : « Câble drapeau » utilise l'étiquette Niimbot U11 (face 1 | face 2 | queue non
/// imprimée) au lieu de l'ancien format A | zone enroulée | B ; le repère câble, qui était dans la zone enroulée,
/// n'existe donc plus dans ce modèle (la queue U11 ne s'imprime pas). Une extrémité par face (voir le modèle).
pub fn builtin_templates(lang: Lang) -> Vec<Template> {
    use Align::*;
    let t = |s: &'static str| translate(lang, s).to_string();
    vec![
        template(
            "builtin-serveur",
            &t("Serveur"),
            &t("Hostname, IP de management, iDRAC/iLO, n° de série et QR (12 × 40)."),
            "12x40",
            vec![
                field("hostname", "Hostname", "esx-01"),
                field("ip", &t("IP mgmt"), "10.0.0.11"),
                field("bmc", "iDRAC / iLO", "iDRAC 10.0.0.111"),
                field("serial", &t("N° de série"), "7XK2J53"),
            ],
            vec![
                LabelElement::Qr(QrElement { id: "qr".into(), zone: None, x: 0.4, y: 0.5, size: 11.0, value: "{{hostname}} {{ip}} {{serial}}".into() }),
                text("host", 12.0, 0.3, 27.6, 4.6, "{{hostname}}", Left, true),
                text("ip", 12.0, 5.0, 27.6, 2.4, "mgmt {{ip}}", Left, false),
                text("bmc", 12.0, 7.4, 27.6, 2.2, "{{bmc}}", Left, false),
                text("sn", 12.0, 9.6, 27.6, 2.1, "S/N {{serial}}", Left, false),
            ],
        ),
        template(
            "builtin-port",
            &t("Port / patch"),
            &t("Switch ou panneau de brassage + port (12 × 30)."),
            "12x30",
            vec![field("switch", &t("Switch / panneau"), "sw-core-01"), field("port", "Port", "Gi1/0/12")],
            vec![
                LabelElement::Icon(IconElement { id: "ico".into(), zone: None, x: 0.3, y: 0.4, size: 4.6, icon: IconName::Switch }),
                text("sw", 5.2, 0.3, 24.5, 4.7, "{{switch}}", Left, true),
                LabelElement::Line(LineElement { id: "sep".into(), zone: None, x1: 0.5, y1: 5.5, x2: 29.5, y2: 5.5, t: 0.25 }),
                text("port", 0.5, 6.0, 29.0, 5.7, "{{port}}", Center, true),
            ],
        ),
        {
            // U11 (2026-12-20, demandes : « c'est n'importe quoi » puis « Un côté sw un côté esxi et inverse la
            // flèche du switch ») : une extrémité par face, en gros. Face 1 (zone « face1 ») = ici, face 2 (« face2 »)
            // = va vers. Une fois plié, chaque face se lit telle qu'imprimée, le haut en haut ; le câble est à gauche
            // de la face 1 et à droite de la face 2 : la flèche est côté câble, vers le haut sur la face 1, vers le bas
            // sur la face 2. Équipement en gras sur la ligne du haut, port sur la ligne du bas, mêmes cadres et
            // groupes (« equip » / « port ») sur les deux faces : mêmes tailles, mêmes lignes. Marges : 1 mm aux
            // bouts de face (pli, bord), texte dans la bande imprimée (0,25-12,25 mm, tête de 12 mm).
            let on = |e: LabelElement, z: Zone| crate::render::with_zone(e, z);
            let mut tpl = template(
                "builtin-drapeau",
                &t("Câble drapeau"),
                &t("U11, 12,5 × 109 : face 1 | face 2 | queue de 35 mm non imprimée, enroulée autour du câble ; les deux faces se collent dos à dos. Une extrémité par face, en gros : face 1 = ici (équipement + port, flèche vers le haut), face 2 = l'autre extrémité (flèche vers le bas) ; flèche côté câble."),
                "u11",
                vec![
                    field("a_equip", &t("Ici : équipement"), "sw-core-01"),
                    field("a_port", &t("Ici : port"), "Gi1/0/12"),
                    field("b_equip", &t("Va vers : équipement"), "esx-01"),
                    field("b_port", &t("Va vers : port"), "vmnic2"),
                ],
                vec![
                    on(LabelElement::Arrow(ArrowElement { id: "a_arr".into(), zone: None, x: 1.0, y: 0.9, w: 3.0, h: 10.6, dir: ArrowDir::Up }), Zone::Face1),
                    on(grouped(text("a_eq", 5.0, 0.6, 31.0, 6.2, "{{a_equip}}", Left, true), "equip"), Zone::Face1),
                    on(grouped(text("a_po", 5.0, 6.8, 31.0, 5.1, "{{a_port}}", Left, false), "port"), Zone::Face1),
                    on(grouped(text("b_eq", 1.0, 0.6, 31.0, 6.2, "{{b_equip}}", Left, true), "equip"), Zone::Face2),
                    on(grouped(text("b_po", 1.0, 6.8, 31.0, 5.1, "{{b_port}}", Left, false), "port"), Zone::Face2),
                    on(LabelElement::Arrow(ArrowElement { id: "b_arr".into(), zone: None, x: 33.0, y: 0.9, w: 3.0, h: 10.6, dir: ArrowDir::Down }), Zone::Face2),
                ],
            );
            // Chaque face a son propre contenu : pas de miroir automatique.
            tpl.size.flag_b_mirror = Some(false);
            tpl
        },
        template(
            "builtin-cable-court",
            &t("Câble court"),
            &t("Texte simple + couleur et VLAN en blanc sur noir (12 × 22)."),
            "12x22",
            vec![field("nom", &t("Texte"), "esx-01a vmnic2"), field("couleur", &t("Couleur"), &t("bleu")), field("vlan", "VLAN", "61")],
            vec![
                text("nom", 0.4, 0.3, 21.2, 6.6, "{{nom}}", Center, true),
                text("coul", 0.4, 7.2, 10.0, 4.4, "{{couleur}}", Left, false),
                inverted(text("vlan", 10.8, 7.2, 10.8, 4.4, "VLAN {{vlan}}", Center, true)),
            ],
        ),
        template(
            "builtin-pdu",
            &t("PDU / alimentation"),
            &t("PDU, prise et voie d'alimentation A/B (15 × 30, bande imprimée 12 mm centrée)."),
            "15x30",
            vec![field("pdu", "PDU", "pdu-r01-a"), field("prise", &t("Prise"), &t("prise 12")), field("voie", &t("Voie"), &t("voie A"))],
            vec![
                LabelElement::Icon(IconElement { id: "ico".into(), zone: None, x: 0.6, y: 2.0, size: 5.4, icon: IconName::Eclair }),
                text("pdu", 6.4, 1.9, 23.0, 5.2, "{{pdu}}", Left, true),
                text("prise", 0.6, 8.0, 16.5, 5.2, "{{prise}}", Left, false),
                inverted(text("voie", 17.6, 8.0, 11.8, 5.2, "{{voie}}", Center, true)),
            ],
        ),
        template(
            "builtin-serveur-14x50",
            &t("Serveur + code-barres"),
            &t("Hostname, IP, QR et n° de série en Code128 (14 × 50, bande imprimée 12 mm centrée)."),
            "14x50",
            vec![field("hostname", "Hostname", "srv-app-01"), field("ip", "IP", "10.0.0.44"), field("serial", &t("N° de série"), "7XK2J53")],
            vec![
                LabelElement::Qr(QrElement { id: "qr".into(), zone: None, x: 0.8, y: 1.3, size: 11.4, value: "{{hostname}} {{ip}} {{serial}}".into() }),
                text("host", 13.2, 1.1, 36.3, 4.4, "{{hostname}}", Left, true),
                text("ip", 13.2, 5.5, 36.3, 2.5, "{{ip}}", Left, false),
                LabelElement::Barcode(BarcodeElement { id: "bc".into(), zone: None, x: 13.2, y: 8.3, w: 36.3, h: 4.5, value: "{{serial}}".into() }),
            ],
        ),
    ]
}

fn num(v: Option<&Value>) -> bool {
    v.is_some_and(Value::is_number)
}
fn string(v: Option<&Value>) -> bool {
    v.is_some_and(Value::is_string)
}

/// Contrôles de `validElement` (champs obligatoires et types) avant désérialisation.
fn valid_element(e: &Value) -> bool {
    let Some(o) = e.as_object() else { return false };
    if !string(o.get("id")) {
        return false;
    }
    if let Some(z) = o.get("zone") {
        if z != "face" && z != "wrap" && z != "face1" && z != "face2" {
            return false;
        }
    }
    let n = |k: &str| num(o.get(k));
    let s = |k: &str| string(o.get(k));
    match o.get("type").and_then(Value::as_str) {
        Some("text") => {
            n("x") && n("y") && n("w") && n("h") && s("text")
                && matches!(o.get("align").and_then(Value::as_str), Some("left" | "center" | "right"))
                && o.get("bold").is_some_and(Value::is_boolean)
        }
        Some("qr") => n("x") && n("y") && n("size") && s("value"),
        Some("barcode") => n("x") && n("y") && n("w") && n("h") && s("value"),
        Some("line") => n("x1") && n("y1") && n("x2") && n("y2") && n("t"),
        Some("frame") => n("x") && n("y") && n("w") && n("h") && n("t"),
        Some("icon") => {
            n("x") && n("y") && n("size")
                && o.get("icon").and_then(Value::as_str).is_some_and(|i| ICON_NAMES.iter().any(|n| crate::icons::icon_key(*n) == i))
        }
        Some("arrow") => n("x") && n("y") && n("w") && n("h") && matches!(o.get("dir").and_then(Value::as_str), Some("left" | "right" | "up" | "down")),
        _ => false,
    }
}

/// Garde les champs connus d'un élément, en ignorant ceux d'un mauvais type (le TypeScript les gardait tels quels).
fn element_from(e: &Value) -> Option<LabelElement> {
    let mut o = e.as_object()?.clone();
    for (k, ok) in [("invert", Value::is_boolean as fn(&Value) -> bool), ("maxSize", Value::is_number), ("r", Value::is_number), ("group", Value::is_string)] {
        if o.get(k).is_some_and(|v| !ok(v)) {
            o.remove(k);
        }
    }
    serde_json::from_value(Value::Object(o)).ok()
}

/// Valide un modèle importé (JSON). Erreur explicite sinon.
pub fn parse_template(json: &Value, new_id: IdGen) -> Result<Template, Msg> {
    let o = json.as_object();
    let schema = o.and_then(|o| o.get("schema")).and_then(Value::as_str);
    let Some(o) = o.filter(|_| schema == Some(SCHEMA) || schema == Some(SCHEMA_KETIQUETTE)) else {
        return Err(Msg::new("Fichier non reconnu (schema « kabel/1 » attendu)."));
    };
    let name = o.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
    let Some(name) = name else { return Err(Msg::new("Nom de modèle manquant.")) };
    let s = o.get("size").and_then(Value::as_object);
    let kind = s.and_then(|s| s.get("kind")).and_then(Value::as_str);
    let size = match (s, kind) {
        (Some(s), Some(k @ ("rect" | "flag"))) if num(s.get("widthMm")) && num(s.get("lengthMm")) => LabelSize {
            width_mm: s["widthMm"].as_f64().unwrap_or_default(),
            length_mm: s["lengthMm"].as_f64().unwrap_or_default(),
            kind: if k == "flag" { SizeKind::Flag } else { SizeKind::Rect },
            wrap_mm: s.get("wrapMm").and_then(Value::as_f64),
            flag_b_mirror: s.get("flagBMirror").and_then(Value::as_bool),
            flag_layout: match s.get("flagLayout").and_then(Value::as_str) {
                Some("u11") => Some(FlagLayout::U11),
                Some("split") => Some(FlagLayout::Split),
                _ => None,
            },
            tail_first: s.get("tailFirst").and_then(Value::as_bool),
        },
        _ => return Err(Msg::new("Format d'étiquette invalide.")),
    };
    if let Some(err) = validate_size(&size) {
        return Err(err);
    }
    let Some(list) = o.get("elements").and_then(Value::as_array).filter(|l| l.len() <= 200) else {
        return Err(Msg::new("Liste d'éléments invalide."));
    };
    let mut elements = Vec::with_capacity(list.len());
    for (i, e) in list.iter().enumerate() {
        match element_from(e).filter(|_| valid_element(e)) {
            Some(el) => elements.push(el),
            None => return Err(Msg::new("Élément n° {i} invalide.").with("i", i + 1)),
        }
    }
    let fields = o
        .get("fields")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|f| {
                    let f = f.as_object()?;
                    Some(FieldDef {
                        key: f.get("key")?.as_str()?.to_string(),
                        label: f.get("label")?.as_str()?.to_string(),
                        example: f.get("example").and_then(Value::as_str).map(String::from),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(sync_fields(Template {
        schema: SCHEMA.into(),
        id: o.get("id").and_then(Value::as_str).map(String::from).unwrap_or_else(new_id),
        name: name.to_string(),
        description: o.get("description").and_then(Value::as_str).map(String::from),
        builtin: None,
        size,
        fields,
        elements,
    }))
}

/// Import : un modèle seul ou une liste de modèles.
pub fn parse_template_file(text: &str, new_id: IdGen) -> Result<Vec<Template>, Msg> {
    let data: Value = serde_json::from_str(text).map_err(|_| Msg::new("JSON illisible."))?;
    let list = match data {
        Value::Array(l) => l,
        other => vec![other],
    };
    list.iter()
        .map(|t| {
            parse_template(t, &mut *new_id).map(|mut t| {
                t.builtin = None;
                t
            })
        })
        .collect()
}

/// Nombres entiers écrits sans « .0 », comme `JSON.stringify`.
fn integers_as_js(v: &mut Value) {
    match v {
        Value::Number(n) => {
            if let Some(f) = n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e15 && !n.is_i64() && !n.is_u64()) {
                *v = Value::from(f as i64);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(integers_as_js),
        Value::Object(o) => o.values_mut().for_each(integers_as_js),
        _ => {}
    }
}

/// Export JSON (indentation 2, sans le drapeau `builtin`).
pub fn export_templates(list: &[Template]) -> String {
    let mut v = Value::Array(
        list.iter()
            .map(|t| serde_json::to_value(Template { builtin: None, ..t.clone() }).expect("modèle sérialisable"))
            .collect(),
    );
    integers_as_js(&mut v);
    serde_json::to_string_pretty(&v).expect("JSON")
}

/// Copie modifiable d'un modèle (« Copier et modifier »).
pub fn clone_template(t: &Template, name: Option<&str>, lang: Lang, new_id: IdGen) -> Template {
    let name = name.map(String::from).unwrap_or_else(|| Msg::new("{nom} (copie)").with("nom", t.name.as_str()).text(lang));
    Template { id: new_id(), name, builtin: None, ..t.clone() }
}
