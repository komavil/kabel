// SPDX-License-Identifier: AGPL-3.0-or-later
//! Portage de `tests/render.test.ts` (rendu, impression, drapeau, séries, codes, import / export), adapté au
//! format U11 et à l'ancien format drapeau.

use kabel_core::codes::{code128_modules, qr_matrix};
use kabel_core::fields::example_values;
use kabel_core::formats::{flag_geometry, flag_parts, formats, mm_to_px, U11};
use kabel_core::i18n::Lang;
use kabel_core::niimbot::encoder::RowKind;
use kabel_core::niimbot::{encode_image, PrintDirection};
use kabel_core::render::{mirror_element, print_image, render_label, Bitmap};
use kabel_core::series::{increment_rows, token_at};
use kabel_core::templates::{builtin_templates, export_templates, parse_template_file};
use kabel_core::*;

fn builtins() -> Vec<Template> {
    builtin_templates(Lang::Fr)
}

fn by_id(id: &str) -> Template {
    builtins().into_iter().find(|t| t.id == id).unwrap()
}

fn px(mm: f64) -> i64 {
    mm_to_px(mm)
}

fn no_id() -> String {
    "id".to_string()
}

#[test]
fn rendu_1_bit_aux_bonnes_dimensions() {
    for t in builtins() {
        let r = render_label(&t, &example_values(&t));
        assert!(r.warnings.is_empty(), "{} : {:?}", t.name, r.warnings);
        let img = &r.image;
        assert_eq!(i64::from(img.width), px(t.size.length_mm), "{}", t.name);
        assert_eq!(i64::from(img.height), px(t.size.width_mm), "{}", t.name);
        assert!(img.data.iter().all(|b| *b <= 1));
        let rgba = img.to_rgba();
        assert!(rgba.chunks(4).all(|p| (p[0] == 0 || p[0] == 255) && p[0] == p[1] && p[1] == p[2] && p[3] == 255));
        assert!(img.black_count() > 200, "{}", t.name);

        // image envoyée : bande de 96 points, puis encodage (printDirection « left » de la D110)
        let p = print_image(img, &t.size, 96);
        assert_eq!(i64::from(p.height), 96.min(px(t.size.width_mm)));
        let enc = encode_image(&p, PrintDirection::Left);
        assert_eq!(enc.cols, 96);
        assert_eq!(i64::from(enc.rows), px(t.size.length_mm));
        let covered: u32 = enc.rows_data.iter().filter(|r| r.kind != RowKind::Check).map(|r| r.repeat).sum();
        assert_eq!(covered, enc.rows);
        assert!(enc.rows_data.iter().any(|r| r.kind == RowKind::Pixels && r.black.as_ref().unwrap().len() == 12));

        let bits = p.pack_bits();
        assert_eq!(bits.bytes_per_row, p.width.div_ceil(8));
        assert_eq!(bits.data.len() as u32, bits.bytes_per_row * p.height);
        assert_eq!(Bitmap::from_packed(p.width, p.height, &bits.data), p);
    }
}

#[test]
fn formats_preregles_en_points() {
    let dims: Vec<(&str, i64, i64)> = formats(Lang::Fr).iter().map(|f| (f.id, px(f.size.length_mm), px(f.size.width_mm))).collect();
    assert_eq!(
        dims,
        vec![
            ("12x40", 320, 96),
            ("12x30", 240, 96),
            ("12x22", 176, 96),
            ("15x30", 240, 120),
            ("14x50", 400, 112),
            ("u11", 872, 100),
            ("12.5x109", 872, 100),
        ]
    );
    let en = formats(Lang::En);
    assert_eq!(en[5].label, "U11 — cable flag 12.5 × 109 mm (37 + 37 + 35 tail)");
}

#[test]
fn etiquette_15mm_bande_centrale() {
    let t = by_id("builtin-pdu");
    let img = render_label(&t, &example_values(&t)).image;
    let p = print_image(&img, &t.size, 96);
    assert_eq!((p.width, p.height), (240, 96));
    assert_eq!(p.black_in(0, 0, 240, 96), img.black_in(0, 12, 240, 108));
}

#[test]
fn sens_d_impression_rotation_left() {
    let t = Template {
        schema: SCHEMA.into(),
        id: "x".into(),
        name: "x".into(),
        description: None,
        builtin: None,
        size: LabelSize { width_mm: 12.0, length_mm: 30.0, kind: SizeKind::Rect, wrap_mm: None, flag_b_mirror: None, flag_layout: None, tail_first: None },
        fields: vec![],
        elements: vec![LabelElement::Line(LineElement { id: "l".into(), zone: None, x1: 0.0, y1: 0.5, x2: 10.0, y2: 0.5, t: 0.25 })],
    };
    let img = render_label(&t, &Values::new()).image;
    let enc = encode_image(&img, PrintDirection::Left);
    let first = enc.rows_data.iter().find(|r| r.kind == RowKind::Pixels).unwrap();
    // ligne en haut à gauche → premières lignes imprimées, colonnes de tête 92-95 (dernier octet)
    assert_eq!(first.row_number, 0);
    let black = first.black.as_ref().unwrap();
    assert_ne!(black[11], 0);
    assert!(black[..11].iter().all(|b| *b == 0));
}

// ---------------------------------------------------------------------------------------------------------------
// Câble drapeau U11 (modèle fourni)

#[test]
fn u11_geometrie() {
    let t = by_id("builtin-drapeau");
    // format U11, faces identiques (pas de miroir de disposition)
    assert_eq!(t.size, LabelSize { flag_b_mirror: Some(false), ..U11 });
    let g = flag_geometry(&t.size);
    assert_eq!((g.face_mm, g.wrap_mm), (37.0, 35.0));
    let p = flag_parts(&t.size);
    assert_eq!((p.mirror_x, p.design_x, p.wrap_x), (0.0, 37.0, 74.0));
}

/// Encre (haut, bas) en points dans la colonne [x0, x1) entre les lignes y0 et y1.
fn ink_rows(img: &Bitmap, x0: i64, x1: i64, y0: i64, y1: i64) -> (i64, i64) {
    let (mut top, mut bot) = (i64::MAX, i64::MIN);
    for y in y0..y1 {
        if img.black_in(x0, y, x1, y + 1) > 0 {
            top = top.min(y);
            bot = bot.max(y);
        }
    }
    (top, bot)
}

/// Demandes (2026-12-20) : « Demande a un agent expert de modifier l'étiquette drapeau pour kabel, c'est
/// n'importe quoi », puis « Un côté sw un côté esxi et inverse la flèche du switch ». Une extrémité par face : face 1
/// (0-37 mm) = ici, flèche vers le haut à gauche (côté câble une fois plié) ; face 2 (37-74 mm) = va vers, flèche vers
/// le bas à droite (côté câble). Équipement en haut, port en bas, mêmes tailles et mêmes lignes sur les deux faces.
#[test]
fn u11_une_extremite_par_face() {
    let t = by_id("builtin-drapeau");
    let r = render_label(&t, &example_values(&t));
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let img = r.image;
    let f2 = px(37.0);
    // une seule extrémité par face : l'équipement « ici » seulement sur la face 1, « va vers » seulement sur la face 2
    let mut v = example_values(&t);
    v.insert("b_equip".into(), String::new());
    v.insert("b_port".into(), String::new());
    let only_a = render_label(&t, &v).image;
    assert!(only_a.black_in(px(5.0), 0, px(36.0), 100) > 300);
    assert_eq!(only_a.black_in(f2, 0, f2 + px(32.0), 100), 0, "face 2 sans « va vers » : seulement la flèche");
    // queue (35 mm) : rien d'imprimé
    assert_eq!(img.black_in(px(74.0), 0, 872, 100), 0);
    // rien hors de la bande de la tête (12 mm centrés : lignes 2 à 97) ni à moins de 1 mm du pli et des bouts de face
    assert_eq!(img.black_in(0, 0, 872, 2), 0);
    assert_eq!(img.black_in(0, 98, 872, 100), 0);
    for x0 in [0, px(36.0), px(73.0)] {
        assert_eq!(img.black_in(x0, 0, x0 + px(1.0), 100), 0, "marge à {x0}");
    }
    // face 1 : flèche x 1,0–4,0, pointe en haut (centre 2,5 mm), coins du haut vides, tige en bas
    let (top, bot) = (px(0.9), px(11.5));
    let cx1 = px(2.5);
    assert!(img.black_in(cx1 - 1, top + 1, cx1 + 1, top + 3) > 0);
    assert_eq!(img.black_in(px(1.0), top, px(1.0) + 2, top + 2), 0);
    assert!(img.black_in(cx1 - 1, bot - 2, cx1 + 1, bot) > 0);
    // face 2 : flèche x 33,0–36,0, pointe en bas (centre 34,5 mm), coins du bas vides : sens inverse de la face 1
    let cx2 = f2 + px(34.5);
    assert!(img.black_in(cx2 - 1, bot - 3, cx2 + 1, bot - 1) > 0);
    assert_eq!(img.black_in(f2 + px(33.0), bot - 2, f2 + px(33.0) + 2, bot), 0);
    assert!(img.black_in(cx2 - 1, top, cx2 + 1, top + 2) > 0);
    // lignes : équipement (y 0,6–6,8) et port (y 6,8–11,9), grandes et à la même hauteur sur les deux faces
    let (e1, p1) = (ink_rows(&img, px(5.0), px(36.0), px(0.6), px(6.8)), ink_rows(&img, px(5.0), px(36.0), px(6.8), px(11.9)));
    let (e2, p2) = (ink_rows(&img, f2 + px(1.0), f2 + px(32.0), px(0.6), px(6.8)), ink_rows(&img, f2 + px(1.0), f2 + px(32.0), px(6.8), px(11.9)));
    assert!(e1.1 - e1.0 >= 28, "équipement trop petit : {e1:?}");
    assert!(p1.1 - p1.0 >= 24, "port trop petit : {p1:?}");
    assert!((e1.1 - e2.1).abs() <= 1 && (p1.1 - p2.1).abs() <= 1, "lignes décalées : {e1:?} {e2:?} {p1:?} {p2:?}");
}

/// Zones « face1 » / « face2 » : une seule face, jamais en miroir (même avec `flagBMirror`), et import JSON accepté.
#[test]
fn zones_face1_face2() {
    let mut t = by_id("builtin-drapeau");
    t.size.flag_b_mirror = Some(true);
    let a = render_label(&t, &example_values(&t)).image;
    t.size.flag_b_mirror = Some(false);
    let b = render_label(&t, &example_values(&t)).image;
    assert_eq!(a, b);
    let json = serde_json::to_string(&by_id("builtin-drapeau")).unwrap();
    assert!(json.contains(r#""zone":"face1""#) && json.contains(r#""zone":"face2""#));
    let back = parse_template_file(&json, &mut no_id).unwrap();
    assert_eq!(back[0].elements, by_id("builtin-drapeau").elements);
    // ancien format (A | zone enroulée | B) : face1 = drapeau A (0 mm), face2 = drapeau B (72 mm)
    t.size = formats(Lang::Fr).into_iter().find(|f| f.id == "12.5x109").unwrap().size;
    let img = render_label(&t, &example_values(&t)).image;
    assert!(img.black_in(px(5.0), 0, px(36.0), 100) > 300);
    assert!(img.black_in(px(73.0), 0, px(104.0), 100) > 300);
    assert_eq!(img.black_in(px(37.0), 0, px(72.0), 100), 0);
}

/// Une flèche haut / bas garde son sens sur la face en miroir (le pli garde le haut en haut) ; gauche / droite s'inversent.
#[test]
fn miroir_de_face_garde_haut_bas() {
    let up = LabelElement::Arrow(ArrowElement { id: "a".into(), zone: None, x: 1.0, y: 1.0, w: 3.0, h: 10.0, dir: ArrowDir::Up });
    assert!(matches!(mirror_element(&up, 37.0), LabelElement::Arrow(a) if a.dir == ArrowDir::Up && a.x == 33.0));
    let down = LabelElement::Arrow(ArrowElement { id: "a".into(), zone: None, x: 1.0, y: 1.0, w: 3.0, h: 10.0, dir: ArrowDir::Down });
    assert!(matches!(mirror_element(&down, 37.0), LabelElement::Arrow(a) if a.dir == ArrowDir::Down));
    let right = LabelElement::Arrow(ArrowElement { id: "a".into(), zone: None, x: 1.0, y: 1.0, w: 3.0, h: 10.0, dir: ArrowDir::Right });
    assert!(matches!(mirror_element(&right, 37.0), LabelElement::Arrow(a) if a.dir == ArrowDir::Left));
    // drapeau en miroir avec une flèche vers le bas « sur les deux faces » : elle passe à droite de la face 1 et pointe
    // toujours vers le bas
    let mut t = by_id("builtin-drapeau");
    t.size.flag_b_mirror = Some(true);
    t.elements = vec![down];
    let img = render_label(&t, &example_values(&t)).image;
    let (cx, bot) = (px(37.0 - 2.5), px(11.0));
    assert!(img.black_in(cx - 1, bot - 3, cx + 1, bot - 1) > 0);
    assert_eq!(img.black_in(px(36.0) - 2, bot - 2, px(36.0), bot), 0);
}

#[test]
fn u11_element_de_queue_ignore_avec_avertissement() {
    let mut t = by_id("builtin-drapeau");
    t.elements.push(LabelElement::Text(TextElement {
        id: "cid".into(),
        zone: Some(Zone::Wrap),
        x: 1.0,
        y: 1.0,
        w: 20.0,
        h: 5.0,
        text: "cable-012".into(),
        align: Align::Center,
        bold: true,
        invert: None,
        max_size: None,
        group: None,
    }));
    let r = render_label(&t, &example_values(&t));
    assert_eq!(r.image.black_in(px(74.0), 0, 872, 100), 0);
    assert_eq!(r.warnings.len(), 1);
    assert_eq!(r.warnings[0].text(Lang::Fr), "Étiquette U11 : la queue ne s'imprime pas, élément « cid » de la zone enroulée ignoré.");
}

#[test]
fn u11_queue_en_premier_image_retournee() {
    let mut t = by_id("builtin-drapeau");
    let img = render_label(&t, &example_values(&t)).image;
    let normal = print_image(&img, &t.size, 96);
    t.size.tail_first = Some(true);
    let first = print_image(&img, &t.size, 96);
    assert_eq!(first, normal.rotate_180());
    // queue en premier : les premières lignes imprimées (gauche de l'image) sont la queue, vides
    let enc = encode_image(&first, PrintDirection::Left);
    let blank: u32 = enc.rows_data.iter().take_while(|r| r.kind != RowKind::Pixels).map(|r| r.repeat).sum();
    assert!(blank >= px(35.0) as u32, "{blank}");
    // et la face 2 (dessin) sort en dernier dans l'ordre normal : les premières lignes sont la face 1
    let enc_n = encode_image(&normal, PrintDirection::Left);
    let lead: u32 = enc_n.rows_data.iter().take_while(|r| r.kind != RowKind::Pixels).map(|r| r.repeat).sum();
    assert!(lead < 16, "{lead}");
}

#[test]
fn ancien_format_drapeau_toujours_rendu() {
    // A | zone enroulée imprimée | B, comme le TypeScript
    let mut t = by_id("builtin-drapeau");
    t.size = formats(Lang::Fr).into_iter().find(|f| f.id == "12.5x109").unwrap().size;
    t.elements.push(LabelElement::Text(TextElement {
        id: "cid".into(),
        zone: Some(Zone::Wrap),
        x: 1.0,
        y: 1.0,
        w: 33.0,
        h: 10.0,
        text: "cable-012".into(),
        align: Align::Center,
        bold: true,
        invert: None,
        max_size: None,
        group: None,
    }));
    let r = render_label(&t, &example_values(&t));
    assert!(r.warnings.is_empty());
    let (face, b) = (px(37.0), px(72.0));
    assert!(r.image.black_in(0, 0, face, 100) > 300);
    assert!(r.image.black_in(face, 0, b, 100) > 100);
    assert!(r.image.black_in(b, 0, b + face, 100) > 300);
}

// ---------------------------------------------------------------------------------------------------------------

#[test]
fn serie_incrementee_rendus_differents() {
    let t = by_id("builtin-port");
    let mut v = example_values(&t);
    v.insert("port".into(), "Gi1/0/1".into());
    let rows = increment_rows(&v, "port", &token_at("Gi1/0/1", 7).unwrap(), "4").unwrap();
    let ports: Vec<&str> = rows.iter().map(|r| r["port"].as_str()).collect();
    assert_eq!(ports, ["Gi1/0/1", "Gi1/0/2", "Gi1/0/3", "Gi1/0/4"]);
    let mut imgs: Vec<Vec<u8>> = rows.iter().map(|r| render_label(&t, r).image.pack_bits().data).collect();
    imgs.sort();
    imgs.dedup();
    assert_eq!(imgs.len(), 4);
}

#[test]
fn codes() {
    let m = qr_matrix("srv-app-01").unwrap();
    assert_eq!(m.len(), 21);
    assert!(m[0][0]);
    let bits = code128_modules("7XK2J53").unwrap();
    assert!(bits.starts_with("11"));
    assert_eq!((bits.len() - 13) % 11, 0);
    assert!(code128_modules("é").is_err());
    assert_eq!(code128_modules("").unwrap_err().key, "Code-barres vide.");
}

#[test]
fn import_export_aller_retour() {
    let list = builtins();
    let back = parse_template_file(&export_templates(&list), &mut no_id).unwrap();
    assert_eq!(back.iter().map(|t| &t.name).collect::<Vec<_>>(), list.iter().map(|t| &t.name).collect::<Vec<_>>());
    assert_eq!(back[2].elements, list[2].elements);
    for (a, b) in back.iter().zip(&list) {
        assert_eq!(a.size, b.size);
        assert_eq!(a.elements, b.elements);
    }
}

#[test]
fn import_refuse_fichier_invalide() {
    assert!(parse_template_file("{", &mut no_id).unwrap_err().key.contains("illisible"));
    assert!(parse_template_file(r#"{"schema":"autre"}"#, &mut no_id).unwrap_err().key.contains("schema"));
    let mut v = serde_json::to_value(&builtins()[0]).unwrap();
    v["elements"] = serde_json::json!([{ "id": "a", "type": "text" }]);
    assert!(parse_template_file(&v.to_string(), &mut no_id).unwrap_err().key.starts_with("Élément"));
}

#[test]
fn import_ancien_schema_ketiquette() {
    let mut v = serde_json::to_value(&builtins()[0]).unwrap();
    v["schema"] = "ketiquette/1".into();
    let t = parse_template_file(&v.to_string(), &mut no_id).unwrap();
    assert_eq!(t[0].schema, SCHEMA);
    assert_eq!(t[0].elements, builtins()[0].elements);
}

/// Demande : « Réimprimer tous aligné ensemble » — sur le U11, équipements de même taille (groupe « equip ») et ports de
/// même taille (groupe « port ») sur les deux faces, quel que soit le texte de chaque face.
#[test]
fn u11_textes_alignes_par_groupe() {
    let t = by_id("builtin-drapeau");
    let mut v = example_values(&t);
    v.insert("a_equip".into(), "SW-CORE-01-AB12345".into());
    v.insert("b_equip".into(), "ESX".into());
    v.insert("a_port".into(), "ETHERNET1-48".into());
    v.insert("b_port".into(), "E1".into());
    let img = render_label(&t, &v).image;
    let f2 = px(37.0);
    // majuscules : même hauteur d'encre face 1 / face 2 (±1 point), ligne équipement puis ligne port
    for (y0, y1) in [(px(0.6), px(6.8)), (px(6.8), px(11.9))] {
        let (t1, b1) = ink_rows(&img, px(5.0), px(36.0), y0, y1);
        let (t2, b2) = ink_rows(&img, f2 + px(1.0), f2 + px(32.0), y0, y1);
        assert!(((b1 - t1) - (b2 - t2)).abs() <= 1 && (b1 - b2).abs() <= 1, "ligne {y0} : {t1}-{b1} / {t2}-{b2}");
    }
    let groups: Vec<_> = t.elements.iter().filter_map(|e| if let LabelElement::Text(x) = e { x.group.clone() } else { None }).collect();
    assert_eq!(groups, ["equip", "port", "equip", "port"]);
}
