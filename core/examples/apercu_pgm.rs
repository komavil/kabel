// SPDX-License-Identifier: AGPL-3.0-or-later
//! Écrit l'aperçu d'un modèle fourni en PGM (contrôle visuel) : cargo run --example apercu_pgm -- <id> <fichier.pgm>
use kabel_core::fields::example_values;
use kabel_core::i18n::Lang;
use kabel_core::render::render_label;
use kabel_core::templates::builtin_templates;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (id, out) = (a.get(1).expect("id du modèle"), a.get(2).expect("fichier .pgm"));
    let t = builtin_templates(Lang::Fr).into_iter().find(|t| &t.id == id).expect("modèle inconnu");
    let img = render_label(&t, &example_values(&t)).image;
    let mut f = format!("P5\n{} {}\n255\n", img.width, img.height).into_bytes();
    f.extend(img.data.iter().map(|&b| if b == 1 { 0u8 } else { 255u8 }));
    std::fs::write(out, f).expect("écriture");
}
