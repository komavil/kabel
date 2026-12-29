// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contenu de la vue Ports (app/src/ports_data.json, généré par tools/docs/schema-ports.py, section Ports v2) :
//! FR et EN complets, tableau 3 colonnes, SVG sans <style> ni style="" (CSP style-src 'self'), aucune CSS dans les
//! données (feuille séparée app/ports.css, chargée par index.html), aucune commande de pare-feu.

use serde_json::Value;

#[test]
fn contenu_ports_fr_en_complet() {
    let v: Value = serde_json::from_str(include_str!("../src/ports_data.json")).unwrap();
    assert_eq!(v["v"], 2);
    assert!(v.get("css").is_none(), "CSS dans les données : générer avec ui_css (CSP style-src 'self')");
    for l in ["fr", "en"] {
        let c = &v[l];
        let lignes = c["lignes"].as_array().unwrap();
        assert!(lignes.iter().all(|r| ["de", "vers", "port", "proto", "opt", "note"].iter().all(|k| r.get(*k).is_some())));
        assert!(lignes.iter().any(|r| r["proto"] == "Bluetooth LE"));
        for port in ["443", "8080", "5173"] {
            assert!(lignes.iter().any(|r| r["port"] == port), "{l} : port {port} absent");
        }
        let schemas = c["schemas"].as_array().unwrap();
        assert!(schemas.len() >= 2);
        for s in schemas {
            let svg = s["svg"].as_str().unwrap();
            assert!(svg.starts_with("<svg") && !svg.contains("<style") && !svg.contains("style="), "{l} {}", s["id"]);
        }
        let copie = c["copie"].as_str().unwrap();
        for cmd in ["nft ", "iptables", "New-NetFirewallRule", "ufw", "netsh", "firewall-cmd"] {
            assert!(!copie.contains(cmd) && !v.to_string().contains(cmd), "commande de pare-feu : {cmd}");
        }
    }
}

#[test]
fn feuille_ports_chargee() {
    let css = include_str!("../ports.css");
    assert!(css.contains(".psv{") && css.contains(".psv .ps-svg .l-tcp"));
    let page = include_str!("../index.html");
    assert!(page.contains("%PORTSCSS%"), "index.html doit charger app/ports.css");
}
