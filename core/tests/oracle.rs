// SPDX-License-Identifier: AGPL-3.0-or-later
//! Oracle : compare kabel-core aux sorties du code TypeScript de référence, enregistrées par
//! `tests/oracle/oracle.gen.ts` dans `tests/fixtures/oracle.json` (niimbluelib 0.50.0, render.ts,
//! qrcode-generator, JsBarcode).
//!
//! - Protocole : octets envoyés à la D110 identiques, paquet par paquet (connexion + impression + RFID), mêmes
//!   informations d'imprimante, même issue (succès ou message d'erreur).
//! - QR et Code128 : matrices / modules identiques.
//! - Rendu : mêmes dimensions ; écart de points mesuré et borné (polices et anticrénelage différents, voir README).

use kabel_core::codes::{code128_modules, qr_matrix};
use kabel_core::niimbot::protocol::{Action, Connector, PrintJob, PrintOptions};
use kabel_core::niimbot::{encode_image, PrintDirection};
use kabel_core::render::{render_label, Bitmap};
use kabel_core::templates::parse_template;
use kabel_core::types::Values;
use serde_json::Value;
use std::sync::OnceLock;

fn fixture() -> &'static Value {
    static F: OnceLock<Value> = OnceLock::new();
    F.get_or_init(|| serde_json::from_str(include_str!("fixtures/oracle.json")).expect("oracle.json"))
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex")).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn bitmap(v: &Value) -> Bitmap {
    let w = v["width"].as_u64().unwrap() as u32;
    let h = v["height"].as_u64().unwrap() as u32;
    Bitmap::from_packed(w, h, &unhex(v["hex"].as_str().unwrap()))
}

struct Replay<'a> {
    transcript: &'a [Value],
    i: usize,
    name: &'a str,
}

impl Replay<'_> {
    /// Fait avancer une machine jusqu'à `Done` / `Failed`, en vérifiant chaque paquet envoyé et en rejouant la
    /// réponse enregistrée.
    fn drive<M>(&mut self, m: &mut M, next: fn(&mut M) -> Action, receive: fn(&mut M, &[u8]), timeout: fn(&mut M)) -> Result<(), String> {
        let mut last_rx: Option<Vec<u8>> = None;
        loop {
            match next(m) {
                Action::Send { data, response_timeout_ms } => {
                    let step = self.transcript.get(self.i).unwrap_or_else(|| panic!("{} : paquet en trop {}", self.name, hex(&data)));
                    assert_eq!(hex(&data), step["tx"].as_str().unwrap(), "{} : paquet n° {}", self.name, self.i);
                    self.i += 1;
                    last_rx = step["rx"].as_str().map(unhex);
                    assert_eq!(response_timeout_ms.is_some(), last_rx.is_some(), "{} : réponse attendue au paquet n° {}", self.name, self.i - 1);
                }
                Action::Await { .. } => match last_rx.take() {
                    Some(rx) => receive(m, &rx),
                    None => timeout(m),
                },
                Action::Sleep { .. } => {}
                Action::Done => return Ok(()),
                Action::Failed(e) => return Err(e.message),
            }
        }
    }
}

#[test]
fn protocole_identique_a_niimbluelib() {
    let scenarios = fixture()["protocol"].as_array().unwrap();
    assert_eq!(scenarios.len(), 7);
    for s in scenarios {
        let name = s["name"].as_str().unwrap();
        let transcript = s["transcript"].as_array().unwrap();
        let mut replay = Replay { transcript, i: 0, name };

        let mut c = Connector::new();
        let r = replay.drive(&mut c, Connector::next, Connector::receive, Connector::timeout);
        assert_eq!(r, Ok(()), "{name} : connexion");
        assert_eq!(replay.i as u64, s["connectPackets"].as_u64().unwrap(), "{name} : paquets de connexion");
        let info = c.info().clone();
        let pi = &s["printerInfo"];
        assert_eq!(info.connect_result.map(u64::from), pi["connectResult"].as_u64(), "{name}");
        assert_eq!(info.protocol_version.map(u64::from), pi["protocolVersion"].as_u64(), "{name}");
        assert_eq!(info.model_id.map(u64::from), pi["modelId"].as_u64(), "{name}");
        assert_eq!(info.serial.as_deref(), pi["serial"].as_str(), "{name}");
        assert_eq!(info.mac.as_deref(), pi["mac"].as_str(), "{name}");
        assert_eq!(info.battery_percents.map(u64::from), pi["batteryPercents"].as_u64(), "{name}");
        assert_eq!(info.printhead_width.map(u64::from), pi["printheadWidth"].as_u64(), "{name}");
        assert_eq!(info.hardware_version.as_deref(), pi["hardwareVersion"].as_str(), "{name}");
        assert_eq!(info.software_version.as_deref(), pi["softwareVersion"].as_str(), "{name}");
        assert_eq!(u64::from(info.auto_shutdown_time), pi["autoShutdownTime"].as_u64().unwrap(), "{name}");
        assert_eq!(info.connection_sound, pi["connectionSound"].as_bool().unwrap(), "{name}");
        assert_eq!(info.power_sound, pi["powerSound"].as_bool().unwrap(), "{name}");
        assert_eq!(info.model().map(|m| m.model), s["model"].as_str(), "{name}");
        assert_eq!(info.print_task(), s["printTask"].as_str(), "{name}");

        let meta = info.model().unwrap();
        let pages = s["pages"].as_array().unwrap().iter().map(|p| encode_image(&bitmap(p), meta.print_direction)).collect();
        let opts = PrintOptions {
            density: s["density"].as_u64().unwrap() as u8,
            copies: s["copies"].as_u64().unwrap() as u32,
            ..PrintOptions::default()
        };
        let mut job = PrintJob::new(pages, opts, u32::from(info.printhead_width.unwrap_or(0)));
        let r = replay.drive(&mut job, PrintJob::next, PrintJob::receive, PrintJob::timeout);
        assert_eq!(r.err().as_deref(), s["error"].as_str(), "{name} : issue");
        assert_eq!(replay.i, transcript.len(), "{name} : paquets manquants");
        assert_eq!(meta.print_direction, PrintDirection::Left);
    }
}

#[test]
fn qr_identique_a_qrcode_generator() {
    for q in fixture()["qr"].as_array().unwrap() {
        let text = q["text"].as_str().unwrap();
        let expected: Vec<String> = q["rows"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_string()).collect();
        let got: Vec<String> = qr_matrix(text).unwrap().iter().map(|r| r.iter().map(|b| if *b { '1' } else { '0' }).collect()).collect();
        assert_eq!(got, expected, "QR « {text} »");
    }
}

#[test]
fn code128_identique_a_jsbarcode() {
    for c in fixture()["code128"].as_array().unwrap() {
        let text = c["text"].as_str().unwrap();
        match (c["modules"].as_str(), code128_modules(text)) {
            (Some(m), Ok(got)) => assert_eq!(got, m, "Code128 « {text} »"),
            (None, Err(e)) => {
                let js = c["error"].as_str().unwrap();
                if js.starts_with("Cannot read properties") {
                    // Plantage de JsBarcode (TypeError) : message propre côté Rust.
                    assert_eq!(e.key, "Code128 : caractère non pris en charge.", "« {text} »");
                } else {
                    assert_eq!(e.to_string(), js, "« {text} »");
                }
            }
            (m, r) => panic!("Code128 « {text} » : attendu {m:?}, obtenu {r:?}"),
        }
    }
}

/// Écart de rendu toléré (part des points différents de l'image entière).
const MAX_DIFF: f64 = 0.06;

#[test]
fn rendu_proche_de_render_ts() {
    let mut report = Vec::new();
    for r in fixture()["renders"].as_array().unwrap() {
        let id = r["id"].as_str().unwrap();
        let t = parse_template(&r["template"], &mut || "x".to_string()).unwrap_or_else(|e| panic!("{id} : {e}"));
        let values: Values = serde_json::from_value(r["values"].clone()).unwrap();
        let expected = bitmap(&r["bitmap"]);
        let got = render_label(&t, &values);
        assert_eq!((got.image.width, got.image.height), (expected.width, expected.height), "{id} : dimensions");
        if let Ok(dir) = std::env::var("KABEL_DUMP") {
            // Comparaison visuelle à la demande : images PBM (P4) écrites dans le dossier donné.
            for (suffix, b) in [("ts", &expected), ("rust", &got.image)] {
                let p = b.pack_bits();
                let mut out = format!("P4\n{} {}\n", p.width, p.height).into_bytes();
                out.extend(&p.data);
                std::fs::write(format!("{dir}/{id}-{suffix}.pbm"), out).expect("écriture PBM");
            }
        }
        let diff = got.image.data.iter().zip(&expected.data).filter(|(a, b)| a != b).count();
        let ratio = diff as f64 / expected.data.len() as f64;
        let black_ts = expected.black_count();
        let black_rs = got.image.black_count();
        report.push(format!("{id}: {diff} points différents ({:.2} %), noirs TS {black_ts} / Rust {black_rs}", ratio * 100.0));
        let ts_warn: Vec<&str> = r["warnings"].as_array().unwrap().iter().map(|w| w.as_str().unwrap()).collect();
        let rs_warn: Vec<String> = got.warnings.iter().map(|w| w.to_string()).collect();
        assert_eq!(rs_warn, ts_warn, "{id} : avertissements");
        assert!(ratio <= MAX_DIFF, "{id} : écart {:.2} % > {:.0} %", ratio * 100.0, MAX_DIFF * 100.0);
    }
    println!("{}", report.join("\n"));
}

#[test]
fn qr_et_code_barres_au_point_pres() {
    // Les QR et codes-barres ne dépendent pas de la police : mêmes points que render.ts dans leur cadre.
    for r in fixture()["renders"].as_array().unwrap() {
        let id = r["id"].as_str().unwrap();
        let t = parse_template(&r["template"], &mut || "x".to_string()).unwrap();
        let values: Values = serde_json::from_value(r["values"].clone()).unwrap();
        let expected = bitmap(&r["bitmap"]);
        let got = render_label(&t, &values).image;
        for el in &t.elements {
            let (x, y, w, h) = match el {
                kabel_core::LabelElement::Qr(e) if t.size.kind == kabel_core::SizeKind::Rect => (e.x, e.y, e.size, e.size),
                kabel_core::LabelElement::Barcode(e) if t.size.kind == kabel_core::SizeKind::Rect => (e.x, e.y, e.w, e.h),
                _ => continue,
            };
            let px = |mm: f64| (mm * 8.0 + 0.5).floor() as u32;
            for yy in px(y)..px(y + h).min(expected.height) {
                for xx in px(x)..px(x + w).min(expected.width) {
                    assert_eq!(got.is_black(xx, yy), expected.is_black(xx, yy), "{id} : {} en ({xx}, {yy})", el.id());
                }
            }
        }
    }
}
