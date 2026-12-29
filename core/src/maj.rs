// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mise à jour de kabel : logique sans réseau ni interface, partagée par l'interface (WASM) et l'appli installée
//! (src-tauri) et testée ici.
//!
//! - comparaison des versions selon SemVer 2.0 (pré-versions comprises : `2.3.0-beta.1` < `2.3.0`) ;
//! - lecture contrôlée de la réponse `GET https://api.github.com/repos/komavil/kabel/releases/latest`
//!   (version, page, date, notes, fichiers dont l'adresse est exactement celle des releases de kabel) ;
//! - fichier attendu selon la façon dont kabel tourne ([`Mode`]) et fichier d'empreintes de la release
//!   (`SHA256SUMS`) ;
//! - lecture de `SHA256SUMS` et empreinte SHA-256 ;
//! - notes de version (Markdown simple) découpées en blocs affichables.

use serde_json::Value;
use std::cmp::Ordering;

pub const REPO: &str = "komavil/kabel";
pub const API_LATEST: &str = "https://api.github.com/repos/komavil/kabel/releases/latest";
pub const DOWNLOAD_PREFIX: &str = "https://github.com/komavil/kabel/releases/download/";
/// Plus gros fichier accepté au téléchargement (installateur ~10 Mo, APK ~30 Mo).
pub const MAX_SIZE: u64 = 200 * 1024 * 1024;
/// Plus gros fichier d'empreintes accepté.
pub const MAX_SUMS: u64 = 64 * 1024;

/// Façon dont kabel tourne (réponse de la commande `mode_maj` de l'appli installée, « web » pour la PWA).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// PWA : la nouvelle version est servie par le serveur, le service worker la prépare, la page se recharge.
    Web,
    /// Windows, installé par l'installateur NSIS.
    Installee,
    /// Windows, zip portable (dossier `kabel-data` à côté de l'exécutable) : page de la version.
    Portable,
    /// Android : APK téléchargé, vérifié puis ouvert par l'installateur du système.
    Android,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        match s {
            "web" => Mode::Web,
            "installee" => Mode::Installee,
            "android" => Mode::Android,
            _ => Mode::Portable,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Mode::Web => "web",
            Mode::Installee => "installee",
            Mode::Portable => "portable",
            Mode::Android => "android",
        }
    }

    /// Libellé (clé française du dictionnaire de l'interface).
    pub fn label_fr(self) -> &'static str {
        match self {
            Mode::Web => "Application web (PWA)",
            Mode::Installee => "Windows, installée (installateur)",
            Mode::Portable => "Windows, portable (.zip)",
            Mode::Android => "Android (APK)",
        }
    }
}

/// Fichier de la release à télécharger pour ce mode (noms de `scripts/build-app.sh`) ; `None` = pas d'installation par kabel (PWA, portable).
pub fn asset_name(mode: Mode, version: &str) -> Option<String> {
    match mode {
        Mode::Installee => Some(format!("kabel-{version}-windows-x64-setup.exe")),
        Mode::Android => Some(format!("kabel-{version}-android.apk")),
        Mode::Web | Mode::Portable => None,
    }
}

/// Fichiers d'empreintes acceptés pour ce mode, par ordre de préférence.
pub fn sums_names(_mode: Mode) -> &'static [&'static str] {
    &["SHA256SUMS"]
}

// ------------------------------------------------------------------------------------------------- versions ---

/// Version SemVer lue (préfixe `v` toléré, métadonnées `+…` ignorées). `None` = mal formée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub core: [u64; 3],
    pub pre: Vec<String>,
}

pub fn parse_version(v: &str) -> Option<Version> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split('+').next().unwrap_or("");
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let nums: Vec<&str> = core.split('.').collect();
    if nums.len() != 3 {
        return None;
    }
    let mut out = [0u64; 3];
    for (i, n) in nums.iter().enumerate() {
        if n.is_empty() || n.len() > 9 || !n.bytes().all(|b| b.is_ascii_digit()) || (n.len() > 1 && n.starts_with('0')) {
            return None;
        }
        out[i] = n.parse().ok()?;
    }
    let pre = match pre {
        None => vec![],
        Some(p) => {
            let ids: Vec<String> = p.split('.').map(String::from).collect();
            if ids.iter().any(|i| i.is_empty() || i.len() > 20 || !i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
                return None;
            }
            ids
        }
    };
    Some(Version { core: out, pre })
}

/// Ordre SemVer 2.0 (§11) : cœur numérique, puis une pré-version passe avant la version finale ; identifiants
/// numériques comparés en nombre et avant les alphanumériques ; liste plus courte d'abord à préfixe égal.
pub fn compare(a: &Version, b: &Version) -> Ordering {
    match a.core.cmp(&b.core) {
        Ordering::Equal => {}
        o => return o,
    }
    match (a.pre.is_empty(), b.pre.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    for (x, y) in a.pre.iter().zip(&b.pre) {
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(p), Ok(q)) => p.cmp(&q),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    a.pre.len().cmp(&b.pre.len())
}

/// `a` est-elle plus récente que `b` ? Version illisible = jamais plus récente.
pub fn plus_recente(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => compare(&x, &y) == Ordering::Greater,
        _ => false,
    }
}

// -------------------------------------------------------------------------------------------------- release ---

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

/// Dernière version publiée (réponse de `releases/latest`, contrôlée).
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub page: String,
    /// Date de publication `AAAA-MM-JJ` (vide si absente).
    pub published: String,
    pub notes: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// Fichier à installer pour ce mode, s'il est dans la release.
    pub fn asset_for(&self, mode: Mode) -> Option<&Asset> {
        asset_name(mode, &self.version).and_then(|n| self.asset(&n))
    }

    /// Fichier d'empreintes de la release pour ce mode.
    pub fn sums_for(&self, mode: Mode) -> Option<&Asset> {
        sums_names(mode).iter().find_map(|n| self.asset(n))
    }

    /// Adresse de l'APK (compatibilité : ancien bouton « ouvrir l'APK »).
    pub fn apk(&self) -> Option<String> {
        self.asset_for(Mode::Android).map(|a| a.url.clone())
    }
}

pub fn is_safe_name(n: &str) -> bool {
    !n.is_empty() && n.len() < 200 && !n.starts_with('.') && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Adresse de téléchargement d'un fichier de la release `version` (version et nom contrôlés).
pub fn download_url(version: &str, name: &str) -> Option<String> {
    (parse_version(version).is_some() && is_safe_name(version) && is_safe_name(name)).then(|| format!("{DOWNLOAD_PREFIX}v{version}/{name}"))
}

/// Lit la réponse JSON de l'API GitHub. Refuse un numéro de version mal formé, une page hors des releases de
/// kabel ; ignore les fichiers dont l'adresse n'est pas exactement celle des releases de kabel.
pub fn parse_release(json: &Value) -> Option<Release> {
    let version = json.get("tag_name")?.as_str()?.trim().trim_start_matches(['v', 'V']).to_string();
    if parse_version(&version).is_none() || !is_safe_name(&version) {
        return None;
    }
    let page = json.get("html_url")?.as_str()?.to_string();
    if !page.starts_with(&format!("https://github.com/{REPO}/releases/")) || page.chars().any(|c| c.is_whitespace() || c == '"') {
        return None;
    }
    let notes = json.get("body").and_then(Value::as_str).unwrap_or("").chars().take(20_000).collect();
    let published = json.get("published_at").and_then(Value::as_str).unwrap_or("").chars().take(10).collect::<String>();
    let published = if published.len() == 10 && published.bytes().all(|b| b.is_ascii_digit() || b == b'-') { published } else { String::new() };
    let assets = json
        .get("assets")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let name = x.get("name")?.as_str()?.to_string();
                    let url = x.get("browser_download_url")?.as_str()?.to_string();
                    let size = x.get("size").and_then(Value::as_u64).unwrap_or(0);
                    (download_url(&version, &name).as_deref() == Some(url.as_str())).then_some(Asset { name, url, size })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Release { version, page, published, notes, assets })
}

// ----------------------------------------------------------------------------------------------- empreintes ---

/// Empreinte SHA-256 (hex minuscule) de `name` dans un fichier `SHA256SUMS` (`<hex>  <nom>` ou `<hex> *<nom>`).
pub fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (h, n) = l.trim().split_once(char::is_whitespace)?;
        let n = n.trim_start().trim_start_matches('*');
        (n == name && h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_ascii_lowercase())
    })
}

pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Erreur de vérification (clé française du dictionnaire, paramètres).
#[derive(Debug, Clone, PartialEq)]
pub enum Refus {
    /// `{f}` absent de SHA256SUMS.
    Absent(String),
    /// Empreinte différente : `{got}`, `{want}`.
    Differente { got: String, want: String },
}

impl Refus {
    /// Texte français (clé du dictionnaire de l'interface) et ses paramètres `{…}`.
    pub fn cle(&self) -> (&'static str, Vec<(&'static str, String)>) {
        match self {
            Refus::Absent(f) => ("{f} absent de SHA256SUMS : installation refusée.", vec![("f", f.clone())]),
            Refus::Differente { got, want } => ("Empreinte SHA-256 différente ({got} au lieu de {want}) : fichier supprimé.", vec![("got", got.clone()), ("want", want.clone())]),
        }
    }

    /// Texte français complet.
    pub fn fr(&self) -> String {
        let (c, p) = self.cle();
        p.iter().fold(c.to_string(), |s, (k, v)| s.replace(&format!("{{{k}}}"), v))
    }
}

/// Compare l'empreinte de `data` à celle publiée pour `name` dans `sums`.
pub fn verify(sums: &str, name: &str, data: &[u8]) -> Result<String, Refus> {
    verify_hex(sums, name, &sha256_hex(data))
}

/// Comme [`verify`], l'empreinte du fichier étant déjà calculée (hex).
pub fn verify_hex(sums: &str, name: &str, got: &str) -> Result<String, Refus> {
    let want = sum_for(sums, name).ok_or_else(|| Refus::Absent(name.to_string()))?;
    let got = got.to_ascii_lowercase();
    if got != want {
        return Err(Refus::Differente { got, want });
    }
    Ok(want)
}

// --------------------------------------------------------------------------------------------------- notes ---

/// Bloc des notes de version.
#[derive(Debug, Clone, PartialEq)]
pub enum Bloc {
    Titre(String),
    Puce(String),
    Texte(String),
}

/// Notes de version (Markdown simple des releases) : titres, puces et paragraphes ; les lignes coupées à la main
/// sont recollées, le gras et le code en ligne retirés. Le texte reste du texte (jamais interprété en HTML).
pub fn blocs(text: &str) -> Vec<Bloc> {
    let net = |t: &str| t.replace("**", "").replace('`', "").trim().to_string();
    let mut out: Vec<Bloc> = vec![];
    for line in text.lines() {
        let l = line.trim_end();
        let t = l.trim_start();
        if t.is_empty() {
            out.push(Bloc::Texte(String::new()));
        } else if let Some(h) = t.strip_prefix("### ").or_else(|| t.strip_prefix("## ")).or_else(|| t.strip_prefix("# ")) {
            out.push(Bloc::Titre(net(h)));
        } else if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            out.push(Bloc::Puce(net(b)));
        } else {
            match out.last_mut() {
                Some(Bloc::Puce(p)) if l.starts_with(' ') => {
                    p.push(' ');
                    p.push_str(&net(t));
                }
                Some(Bloc::Texte(p)) if !p.is_empty() => {
                    p.push(' ');
                    p.push_str(&net(t));
                }
                _ => out.push(Bloc::Texte(net(t))),
            }
        }
    }
    out.retain(|b| !matches!(b, Bloc::Texte(t) if t.is_empty()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions_semver() {
        // cas de kconnect
        assert!(plus_recente("0.2.10", "0.2.9"));
        assert!(plus_recente("v0.3.0", "0.2.6"));
        assert!(!plus_recente("0.2.6", "0.2.6"));
        assert!(!plus_recente("0.2.5", "0.2.6"));
        assert!(!plus_recente("0.2.6-beta.1", "0.2.6"));
        // cas de kabel 2.x
        assert!(plus_recente("2.0.1", "2.0.0"));
        assert!(plus_recente("v2.1.0", "2.0.9"));
        assert!(!plus_recente("1.9.9-beta", "2.0.0"));
        // pré-versions (SemVer §11)
        assert!(plus_recente("2.3.0", "2.3.0-beta.1"), "la version finale passe après sa pré-version");
        assert!(plus_recente("2.3.0-beta.2", "2.3.0-beta.1"));
        assert!(plus_recente("2.3.0-beta.10", "2.3.0-beta.9"), "identifiants numériques comparés en nombre");
        assert!(plus_recente("2.3.0-rc.1", "2.3.0-beta.9"));
        assert!(plus_recente("2.3.0-alpha.1", "2.3.0-alpha"), "liste plus longue après");
        assert!(plus_recente("2.3.0-alpha.beta", "2.3.0-alpha.1"), "alphanumérique après numérique");
        assert!(!plus_recente("2.3.0+build.5", "2.3.0"), "métadonnées ignorées");
        // pré-versions publiées : 0.0.1-alpha < 0.0.1 et < 0.0.2-alpha
        assert!(plus_recente("0.0.1", "0.0.1-alpha"));
        assert!(plus_recente("0.0.2-alpha", "0.0.1-alpha"));
        assert!(plus_recente("0.0.2-alpha", "0.0.1"));
        assert!(!plus_recente("0.0.1-alpha", "0.0.1-alpha"));
        // illisibles
        assert!(!plus_recente("latest", "2.0.0"));
        assert!(!plus_recente("2.0", "1.0.0"));
        assert!(!plus_recente("2.01.0", "1.0.0"));
        assert!(!plus_recente("3.0.0-", "2.0.0"));
    }

    fn reponse() -> Value {
        let dl = |n: &str| format!("https://github.com/komavil/kabel/releases/download/v2.3.0/{n}");
        json!({
            "tag_name": "v2.3.0",
            "html_url": "https://github.com/komavil/kabel/releases/tag/v2.3.0",
            "published_at": "2027-01-10T08:00:00Z",
            "body": "## Ajouté\n- section **Mise à jour**",
            "assets": [
                {"name": "kabel-2.3.0-windows-x64-setup.exe", "browser_download_url": dl("kabel-2.3.0-windows-x64-setup.exe"), "size": 11},
                {"name": "kabel-2.3.0-android.apk", "browser_download_url": dl("kabel-2.3.0-android.apk"), "size": 22},
                {"name": "SHA256SUMS", "browser_download_url": dl("SHA256SUMS"), "size": 5},
                {"name": "evil.exe", "browser_download_url": "https://example.org/evil.exe", "size": 1},
                {"name": "kabel-2.3.0-android.apk", "browser_download_url": "https://github.com/autre/kabel/releases/download/v2.3.0/kabel-2.3.0-android.apk", "size": 1},
                {"name": "../x", "browser_download_url": dl("../x"), "size": 1}
            ]
        })
    }

    #[test]
    fn lecture_de_la_release() {
        let r = parse_release(&reponse()).unwrap();
        assert_eq!(r.version, "2.3.0");
        assert_eq!(r.published, "2027-01-10");
        assert!(r.notes.contains("Mise à jour"));
        let noms: Vec<&str> = r.assets.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(noms, ["kabel-2.3.0-windows-x64-setup.exe", "kabel-2.3.0-android.apk", "SHA256SUMS"]);
        assert_eq!(r.asset_for(Mode::Installee).unwrap().size, 11);
        assert_eq!(r.asset_for(Mode::Android).unwrap().size, 22);
        assert!(r.asset_for(Mode::Web).is_none() && r.asset_for(Mode::Portable).is_none());
        assert_eq!(r.sums_for(Mode::Android).unwrap().name, "SHA256SUMS");
        assert_eq!(r.sums_for(Mode::Installee).unwrap().name, "SHA256SUMS");
        assert!(r.apk().unwrap().ends_with("/v2.3.0/kabel-2.3.0-android.apk"));
        for (k, v) in [("tag_name", json!("v2.3.0; rm -rf /")), ("tag_name", json!("latest")), ("html_url", json!("https://evil.example/x")), ("html_url", json!("https://github.com/autre/kabel/releases/tag/v2.3.0"))] {
            let mut bad = reponse();
            bad[k] = v;
            assert!(parse_release(&bad).is_none(), "{k} accepté");
        }
        let mut sans = reponse();
        sans["published_at"] = json!("<script>");
        assert_eq!(parse_release(&sans).unwrap().published, "");
    }

    #[test]
    fn noms_et_adresses() {
        assert_eq!(asset_name(Mode::Installee, "2.3.0").unwrap(), "kabel-2.3.0-windows-x64-setup.exe");
        assert_eq!(asset_name(Mode::Android, "2.3.0").unwrap(), "kabel-2.3.0-android.apk");
        assert_eq!(asset_name(Mode::Web, "2.3.0"), None);
        assert_eq!(download_url("2.3.0", "SHA256SUMS").unwrap(), "https://github.com/komavil/kabel/releases/download/v2.3.0/SHA256SUMS");
        assert_eq!(download_url("2.3.0/../x", "a"), None);
        assert_eq!(download_url("2.3.0", "../a"), None);
        for m in [Mode::Web, Mode::Installee, Mode::Portable, Mode::Android] {
            assert_eq!(Mode::parse(m.code()), m);
        }
        assert_eq!(Mode::parse("autre"), Mode::Portable);
    }

    #[test]
    fn sha256sums() {
        let h = sha256_hex(b"abc");
        assert_eq!(h, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let sums = format!("{h}  kabel-2.3.0-android.apk\n{}  *kabel-2.3.0-windows-x64-setup.exe\n", "A".repeat(64));
        assert_eq!(sum_for(&sums, "kabel-2.3.0-android.apk").unwrap(), h);
        assert_eq!(sum_for(&sums, "kabel-2.3.0-windows-x64-setup.exe").unwrap(), "a".repeat(64));
        assert_eq!(sum_for(&sums, "kabel-2.3.0-web.tar.gz"), None);
        assert_eq!(sum_for("zz  x\n", "x"), None);
        assert_eq!(verify(&sums, "kabel-2.3.0-android.apk", b"abc").unwrap(), h);
        assert_eq!(verify_hex(&sums, "kabel-2.3.0-android.apk", &h.to_uppercase()).unwrap(), h);
        assert!(matches!(verify(&sums, "kabel-2.3.0-android.apk", b"abd"), Err(Refus::Differente { .. })));
        assert_eq!(verify(&sums, "autre.apk", b"abc"), Err(Refus::Absent("autre.apk".into())));
        assert_eq!(Refus::Absent("x.apk".into()).fr(), "x.apk absent de SHA256SUMS : installation refusée.");
        let d = Refus::Differente { got: "a".into(), want: "b".into() };
        assert_eq!(d.fr(), "Empreinte SHA-256 différente (a au lieu de b) : fichier supprimé.");
    }

    #[test]
    fn notes_recollees() {
        let b = blocs("kabel 2.3.0 : **gras**\nsuite\n\n### Modifié\n- Page Ports : ligne\n  coupée\n- `deux`\n<b>x</b>\n");
        assert_eq!(
            b,
            [
                Bloc::Texte("kabel 2.3.0 : gras suite".into()),
                Bloc::Titre("Modifié".into()),
                Bloc::Puce("Page Ports : ligne coupée".into()),
                Bloc::Puce("deux".into()),
                Bloc::Texte("<b>x</b>".into()),
            ]
        );
    }
}
