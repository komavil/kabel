# kabel-core

Cœur métier de kabel en Rust : modèles d'étiquettes, rendu 1 bit pour la Niimbot D110, protocole d'impression
Niimbot, interface FR/EN. Bibliothèque pure, sans E/S ni dépendance système : elle compile en natif et en
`wasm32-unknown-unknown`. Utilisée par l'interface Leptos de kabel 2.0 (`../app/`, crate `kabel-app`), qui a
remplacé l'interface TypeScript de kabel 1.x.

Créé le 2026-12-20 : portage du TypeScript de kabel 1.2.0 (`src/*.ts`, supprimé du dépôt en 2.0 ; à relire dans le
tag `v1.2.0`) avec le même comportement, vérifié contre le code de référence par un oracle (voir « Vérification »).
L'oracle (`tests/fixtures/oracle.json`) est figé dans le dépôt : les tests passent sans le TypeScript ; pour le
régénérer, extraire le tag `v1.2.0` et lancer `tests/oracle/oracle.gen.ts` (vitest) depuis cet arbre.

Licence : **AGPL-3.0-or-later** (comme tout kabel depuis la 2.0, voir `../LICENSE`) ; la police Liberation Sans
garde sa licence SIL OFL 1.1.

## Contenu

| Module | Porté de | Rôle |
|---|---|---|
| `types` | `types.ts` | Modèle JSON `kabel/1` (serde), éléments, tailles, historique |
| `templates` | `templates.ts` | Modèles fournis (FR/EN), validation à l'import (`kabel/1` et ancien `ketiquette/1`), export, copie |
| `formats` | `formats.ts` | Formats préréglés, conversion mm → points (8 pts/mm), bande imprimée, géométrie drapeau / U11 |
| `fields` | `fields.ts` | Champs `{{clé}}` : remplacement, liste, synchronisation, valeurs d'exemple |
| `series` | `series.ts` | Incrément au curseur, plages `Gi1/0/1-48`, numérotation `cable-{n:3}`, CSV, lots |
| `icons` | `icons.ts` | 8 icônes (tracés SVG 24 × 24), libellés traduits |
| `codes` | `codes.ts` | QR (comme qrcode-generator) et Code128 automatique (comme JsBarcode) |
| `render` | `render.ts` | Rendu 1 bit de l'étiquette, câble drapeau, bande imprimée, compactage 8 pts/octet |
| `niimbot` | `@mmote/niimbluelib` 0.50.0 | Paquets, encodage d'image, connexion et tâche d'impression D110 |
| `i18n` | `i18n.ts` | Dictionnaire FR → EN (le même, 264 entrées, + 6 propres au crate), messages traduisibles |

Dépendances (toutes en Rust pur) : `serde`/`serde_json`, `tiny-skia` (rastérisation anticrénelée), `ab_glyph`
(contours des glyphes), `qrcode` (codage QR, Reed-Solomon, placement), `svgtypes` (tracés des icônes).
Police embarquée : **Liberation Sans 2.1.5** Regular et Bold (`assets/fonts/`, licence SIL OFL 1.1, voir `OFL.txt`),
métriques identiques à Arial, la police demandée par le TypeScript.

Ajout 2.0 pour l'interface : `niimbot::models::all_models()` (table complète des modèles, pour filtrer les
imprimantes trouvées par leur nom).

## API principale (pour le frontend)

```rust
use kabel_core::{i18n::Lang, templates, fields, render, niimbot};

let list = templates::builtin_templates(Lang::Fr);           // modèles fournis
let t = &list[0];
let values = fields::example_values(t);                       // ou saisie / lot (series::build_batch)
let r = render::render_label(t, &values);                     // r.image : Bitmap 1 bit, r.warnings : Vec<Msg>
let rgba = r.image.to_rgba();                                 // aperçu (ImageData d'un canvas)
let page = kabel_core::encode_for_d110(&r.image, &t.size);    // bande 96 pts + rotation « left »
```

- Messages : `i18n::Msg` (clé française + paramètres) ; `msg.text(Lang::En)` pour l'afficher. Toutes les erreurs
  métier (`parse_template_file`, `build_batch`, `token_series`, `qr_matrix`…) sont des `Msg`.
- Langue : `Lang::detect(localStorage("kabel.langue"), navigator.language)`, `i18n::tr`, `i18n::translate`.
- Séries : `series::token_at(texte, curseur)` (positions en caractères ; `utf16_to_char_index` convertit le
  `selectionStart` du navigateur), `increment_rows`, `expand_range`, `sequence`, `build_batch`.
- Formats : `formats::formats(lang)`, `format_size(id)`, `edit_area(size, zone)`, `flag_parts(size)`.

### Impression (machine à états, sans transport)

Le crate ne parle pas Bluetooth : il dit quoi écrire et digère ce qui est reçu. Le frontend relie la
caractéristique série (Web Bluetooth dans la PWA, plugin blec dans l'appli) :

```rust
use niimbot::protocol::{Action, Connector, PrintJob, PrintOptions, clamp_copies, clamp_density};

let mut c = Connector::new();             // puis même boucle pour PrintJob
loop {
    match c.next() {
        Action::Send { data, .. } => { /* attendre PACKET_INTERVAL_MS (10 ms) puis écrire `data` */ }
        Action::Await { timeout_ms } => { /* notifications → c.receive(&octets) ; rien après timeout_ms → c.timeout() */ }
        Action::Sleep { ms } => { /* attendre */ }
        Action::Done => break,
        Action::Failed(e) => return Err(e),  // e.message = texte de niimbluelib
    }
}
let info = c.info();                       // modèle, n° de série, batterie, largeur de tête, versions, RFID…
let meta = info.model().unwrap();          // D110 : densité 1-3 (défaut 2), sens « left »
let opts = PrintOptions { density: clamp_density(2.0, meta.density_min, meta.density_max),
                          copies: clamp_copies(1.0), ..PrintOptions::default() };
let mut job = PrintJob::new(pages, opts, info.printhead_width.unwrap_or(0).into());
// job.progress() : phase, pages terminées / total, avancement de la page
```

`Request::new(niimbot::protocol::heartbeat_packet(info.protocol_version), 500)` + `parse_heartbeat` donnent l'état
(capot, papier, batterie) entre deux impressions.

## Déroulé d'impression porté

Celui que `src/printer.ts` obtient de niimbluelib 0.50.0 avec la tâche « D110 » :

1. Connexion : `Connect` (préfixe 0x03) ; si le résultat vaut 3, `PrinterStatusData` donne la version de protocole ;
   puis modèle, n° de série, adresse, batterie, extinction auto, deux réglages de son, battement de cœur
   « infos » (versions, largeur de tête) avec repli sur les versions matérielle / logicielle, capacités si protocole
   ≥ 4, puis lecture RFID / papier / RFID2. Les informations facultatives en erreur sont ignorées, comme `safeGet`.
2. Impression : densité, type d'étiquette, début ; pour chaque page : effacement, début de page, taille
   (lignes × colonnes), quantité, lignes d'image (lignes vides 0x84, lignes indexées 0x83 si ≤ 6 points noirs, sinon
   0x85 ; lignes identiques fusionnées), fin de page ; sondage de l'état toutes les 100 ms (délai 8 s, 2 tentatives)
   jusqu'à la page attendue ; sondage final ; fin d'impression, **envoyée aussi après une erreur** (son erreur
   remplace alors l'erreur d'origine, comme le `finally` de `printer.ts`) ; puis lecture RFID (évènement `printend`).

## Câble drapeau U11

Format `u11` : étiquette Niimbot U11 (U12 à U15 = mêmes, autres couleurs), 12,5 × 109 mm, 65 par rouleau
(<https://www.niimbotlabel.com/products/niimbot%E2%84%A2-d11-label-sticker-refills>) : face 1 (0–37 mm) | face 2
(37–74 mm) | queue de 35 mm (74–109, 7 mm de large, centrée, **non imprimée**) qui s'enroule autour du câble ; les
deux faces se collent ensuite dos à dos.

Pli : la face 2 se rabat sur la face 1 le long du trait à 37 mm (rotation de 180° autour d'un axe parallèle au
câble). Regardée de son côté, chaque face se lit **telle qu'imprimée, sans miroir ni rotation, le haut en haut** ; seul
le côté câble change : il est à droite de la face 2 telle qu'imprimée (la queue la suit) et à gauche de la face 1. Donc :
- un élément de zone `face1` / `face2` n'est imprimé que sur la face 1 (0–37 mm) / la face 2 (37–74 mm), sans
  miroir (ancien format : drapeau A / drapeau B) ;
- le dessin du modèle (zone `face`) est imprimé sur la **face 2** ;
- la **face 1** reçoit le même dessin à l'identique si `flagBMirror` vaut `false` (modèle fourni), sinon en miroir de
  disposition (positions, alignements et flèches gauche ↔ droite inversés ; flèches haut / bas **inchangées** :
  le pli garde le haut en haut — avant le 2026-12-20 elles étaient inversées, ce qui donnait deux sens opposés le long
  du même câble) ;
- rien dans la queue : un élément de la zone `wrap` est ignoré avec un avertissement.

Option `tailFirst` (« queue en premier ») : si le rouleau sort la queue en premier, l'image envoyée est tournée de
180° (`print_image`), l'aperçu ne change pas. Par défaut, queue en dernier.

Le modèle fourni « Câble drapeau » utilise U11 (champs : équipement / port d'ici, équipement / port d'en face) avec
une extrémité par face : face 1 (`face1`) = ici, flèche vers le haut côté câble (gauche) ; face 2 (`face2`) = l'autre
extrémité, flèche vers le bas côté câble (droite) ; équipement en gras en haut, port en bas (cotes dans
`templates.rs`, contrôle dans `tests/render.rs`, aperçus dans `docs/ui/u11/`). L'ancien format (`12.5x109`, A | zone
enroulée imprimée | B) reste disponible sous le nom « Ancien câble drapeau… » pour les modèles déjà enregistrés (un
`size` sans `flagLayout` est lu comme l'ancien format).

## Vérification

```
cargo test                                   # 50 tests
cargo clippy --all-targets -- -D warnings
cargo build --target wasm32-unknown-unknown
```

- `tests/oracle.rs` compare au code TypeScript de référence, enregistré dans `tests/fixtures/oracle.json` par
  `tests/oracle/oracle.gen.ts` (depuis `kabel/` : `npx vitest run --config core/tests/oracle/vitest.config.mjs`,
  Node de `scripts/env-app.sh`). Le script joue une fausse D110 dans un client niimbluelib 0.50.0 et note chaque
  paquet envoyé et la réponse rendue.
  - **Protocole : octets identiques**, paquet par paquet, sur 7 scénarios (2 324 paquets) : modèle serveur en 2
    exemplaires (protocole v3), drapeau densité 3 (protocole v1), lot de 3 ports, 14 × 50 avec code-barres
    (protocole 1), 4 pages synthétiques sans largeur de tête connue (mode de comptage « total », images de 300 points
    de long avec lignes de contrôle), 2 pages avec tête de 96 points, erreur « capot ouvert » au début de page (fin
    d'impression quand même, puis RFID). Mêmes informations d'imprimante, même issue.
  - **QR : matrices identiques** (6 textes, versions 1 à 13, UTF-8 avec accents et €). **Code128 : modules identiques** (15 textes,
    jeux A/B/C, SHIFT, caractères de contrôle, erreurs).
  - **Rendu** : mêmes dimensions et mêmes avertissements pour les 6 modèles fournis (dans le format qu'ils ont en
    TypeScript, donc l'ancien drapeau) et un modèle d'essai (8 icônes, flèches, cadres arrondis, lignes obliques,
    texte inversé). QR et codes-barres identiques au point près. Écart mesuré sur l'image entière :

    | Modèle | Points différents |
    |---|---|
    | serveur | 1,63 % |
    | port | 1,58 % |
    | drapeau (ancien format) | 3,95 % |
    | câble court | 5,86 % |
    | PDU | 3,48 % |
    | serveur 14 × 50 | 0,59 % |
    | essai (icônes, cadres, lignes) | 0,79 % |

    Tolérance du test : 6 %. Comparaison visuelle à la demande : `KABEL_DUMP=/un/dossier cargo test --test oracle`
    écrit les deux rendus en PBM (équivalent de `tests/apercu.test.ts`).
- `tests/render.rs`, `tests/series.rs`, `tests/i18n.rs` : portage de `render.test.ts`, `series.test.ts`,
  `i18n.test.ts`, plus U11 (géométrie, faces, queue vide, sans miroir, queue en premier, ancien format). Le test
  i18n vérifie aussi que le dictionnaire est celui de `../src/i18n.ts` (ignoré si le crate est isolé du dépôt).
- `tests/protocol.rs` : trames, notification fragmentée, délai dépassé, erreur imprimante, bornes de kabel.

Non testé : l'impression réelle (pas d'imprimante sur la machine de build), comme pour le TypeScript.

## Écarts connus avec le TypeScript

- **Texte** : Liberation Sans embarquée, rastérisée par tiny-skia, au lieu du canvas (Skia de @napi-rs/canvas en
  test, moteur du navigateur en production). Mêmes métriques (largeurs identiques au millième de point à la taille
  100, crénage de la table `kern`, ligne « middle » calculée sur les métriques typographiques OS/2 comme Skia),
  mais Skia arrondit la taille de police (environ 1/64 de point) : quand le texte est réduit pour tenir dans son
  cadre, l'itération peut s'arrêter un cran plus tôt ou plus tard (texte 2 à 3 % plus grand ou plus petit). Bords
  des glyphes différents d'un point (anticrénelage, couverture corrigée par `TEXT_COVERAGE_GAMMA`). D'où les écarts
  du tableau ; aucun texte n'est coupé ni déplacé hors de son cadre. En production le TypeScript dépendait de la
  police du système ; le Rust donne le même rendu partout.
- Positions du curseur en caractères (points de code), pas en unités UTF-16 : identique pour l'ASCII, convertir
  avec `utf16_to_char_index` sinon.
- `{n:W}` : largeur bornée à 1 000 (`MAX_PAD`) au lieu d'une erreur de JavaScript au-delà.
- Code128 : un caractère qui faisait planter JsBarcode (« Ñ », TypeError) donne « Code128 : caractère non pris en
  charge. » (traduit).
- Import : les champs inconnus d'un élément sont perdus (le TypeScript les gardait tels quels) ; les champs
  `invert`, `maxSize`, `r` de mauvais type sont retirés.
- Langue passée explicitement (`Lang`) au lieu d'une variable globale lue au chargement.
- Protocole : sondage de l'état en séquence (attente, requête, réponse) au lieu d'un `setInterval` ; les octets
  envoyés sont les mêmes. Le battement de cœur périodique n'est pas lancé par le crate (kabel l'arrête de toute façon
  pendant l'impression) : `Request` + `heartbeat_packet` au rythme voulu par le frontend.
- Ajouts : format U11 et option `tailFirst`, modèle fourni « Câble drapeau » en U11 sans repère central (la queue
  ne s'imprime pas), ancien format renommé.
- Poids : les deux polices font 825 Ko dans le binaire WASM.

## Contrôle visuel

`cargo run -p kabel-core --example apercu_pgm -- <id-modèle-fourni> sortie.pgm` écrit l aperçu 1 bit d un modèle fourni (PGM, lisible par tout visualiseur d images).
