// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sauvegarde de l'application, côté **appli installée** (natif : Windows, Android, Linux) : réglages de la
//! sauvegarde planifiée, état (dernière réussite / dernier échec), écriture sûre d'un `.kbak` dans le dossier de
//! destination (local, partage SMB monté ou chemin UNC Windows, NFS monté), rétention, test de la destination,
//! liste des sauvegardes, et chiffrement de la phrase de passe gardée pour les sauvegardes planifiées.
//!
//! Sans dépendance à Tauri : testé en natif par `cargo test` (`core/tests/appbackup.rs`). Le contenu du fichier
//! (format `.kbak` v1) est dans [`crate::kbak`].

use crate::kbak;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::Aes256Gcm;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Nom du fichier des réglages dans le dossier de configuration de l'appli.
pub const CONFIG_FILE: &str = "backup.json";
/// Nom du fichier d'état (dernière réussite / dernier échec), non sauvegardé.
pub const STATUS_FILE: &str = "backup-status.json";
/// Chemin de l'élément « réglages de la sauvegarde planifiée » dans le `.kbak`.
pub const CONFIG_ENTRY: &str = "data/backup-settings.json";
/// Rétention maximale proposée.
pub const MAX_RETENTION: usize = 365;

/// Réglages de la sauvegarde planifiée (sauvegardés dans le `.kbak`, sauf la phrase de passe).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Dossier de destination ; vide = dossier par défaut de l'appli.
    pub dir: String,
    /// Nombre de sauvegardes gardées pour ce poste (au moins 1).
    pub retention: usize,
    /// Sauvegarde à chaque démarrage de l'appli.
    pub on_start: bool,
    /// Sauvegarde toutes les 24 h tant que l'appli tourne.
    pub daily: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { dir: String::new(), retention: kbak::DEFAULT_RETENTION, on_start: false, daily: false }
    }
}

impl Config {
    /// Réglages bornés (rétention 1 à [`MAX_RETENTION`], chemin sans espaces autour).
    pub fn normalized(mut self) -> Config {
        self.retention = self.retention.clamp(1, MAX_RETENTION);
        self.dir = self.dir.trim().to_string();
        self
    }
}

/// État de la dernière sauvegarde (affiché dans l'interface).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    /// Date ISO de la dernière réussite.
    pub last_ok: Option<String>,
    /// Chemin complet du dernier fichier écrit.
    pub last_file: Option<String>,
    /// Date ISO et texte du dernier échec (effacés à la réussite suivante).
    pub last_error_at: Option<String>,
    pub last_error: Option<String>,
}

/// Fichier de sauvegarde trouvé dans la destination.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub name: String,
    pub size: u64,
    /// En-tête lu sans phrase de passe ; `None` si illisible (fichier tronqué, autre format).
    pub app: Option<String>,
    pub version: Option<String>,
    pub created: Option<String>,
    pub host: Option<String>,
}

fn io(e: std::io::Error, what: &str, p: &Path) -> String {
    format!("{what} {} : {e}", p.display())
}

/// Lit un fichier JSON (absent ou illisible = valeur par défaut).
pub fn load_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Écrit un fichier de façon sûre : fichier temporaire dans le même dossier, `fsync`, puis renommage.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_file(path, bytes, false)
}

fn write_file(path: &Path, bytes: &[u8], private: bool) -> Result<(), String> {
    let dir = path.parent().ok_or_else(|| format!("chemin sans dossier : {}", path.display()))?;
    fs::create_dir_all(dir).map_err(|e| io(e, "création du dossier", dir))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("kabel");
    let tmp = dir.join(format!(".{name}.tmp"));
    let res = (|| {
        let mut o = fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut f = o.open(&tmp).map_err(|e| io(e, "écriture de", &tmp))?;
        f.write_all(bytes).map_err(|e| io(e, "écriture de", &tmp))?;
        f.sync_all().map_err(|e| io(e, "écriture de", &tmp))?;
        drop(f);
        fs::rename(&tmp, path).map_err(|e| io(e, "renommage vers", path))
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

pub fn save_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    write_atomic(path, &serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?)
}

/// Écrit la sauvegarde `name` dans `dir`, relit le fichier écrit pour vérifier qu'il est identique, puis applique
/// la rétention (`keep` fichiers de cet hôte). Renvoie le chemin écrit et les fichiers supprimés.
pub fn store(dir: &Path, name: &str, bytes: &[u8], app: &str, host: &str, keep: usize) -> Result<(PathBuf, Vec<String>), String> {
    if name.contains(['/', '\\']) || !name.ends_with(&format!(".{}", kbak::EXTENSION)) {
        return Err(format!("nom de fichier refusé : {name}"));
    }
    let path = dir.join(name);
    write_atomic(&path, bytes)?;
    let back = fs::read(&path).map_err(|e| io(e, "relecture de", &path))?;
    if kbak::sha256_hex(&back) != kbak::sha256_hex(bytes) {
        return Err(format!("relecture différente de ce qui a été écrit : {}", path.display()));
    }
    let removed = apply_retention(dir, app, host, keep)?;
    Ok((path, removed))
}

/// Supprime les sauvegardes de `app` / `host` au-delà des `keep` plus récentes. Ne touche à aucun autre fichier.
pub fn apply_retention(dir: &Path, app: &str, host: &str, keep: usize) -> Result<Vec<String>, String> {
    let names = file_names(dir)?;
    let victims = kbak::retention_victims(&names, app, host, keep);
    for v in &victims {
        let p = dir.join(v);
        fs::remove_file(&p).map_err(|e| io(e, "suppression de", &p))?;
    }
    Ok(victims)
}

fn file_names(dir: &Path) -> Result<Vec<String>, String> {
    let rd = fs::read_dir(dir).map_err(|e| io(e, "lecture du dossier", dir))?;
    Ok(rd.filter_map(|e| e.ok()).filter(|e| e.file_type().is_ok_and(|t| t.is_file())).filter_map(|e| e.file_name().into_string().ok()).collect())
}

/// « Tester la destination » : crée le dossier si besoin, écrit un petit fichier, le relit, le supprime.
pub fn test_destination(dir: &Path, nonce: &str) -> Result<(), String> {
    if dir.as_os_str().is_empty() {
        return Err("dossier de destination vide".into());
    }
    fs::create_dir_all(dir).map_err(|e| io(e, "création du dossier", dir))?;
    let p = dir.join(format!(".kabel-test-{nonce}.tmp"));
    let content = format!("kabel test {nonce}\n");
    let r = (|| {
        let mut f = fs::File::create(&p).map_err(|e| io(e, "écriture de", &p))?;
        f.write_all(content.as_bytes()).map_err(|e| io(e, "écriture de", &p))?;
        f.sync_all().map_err(|e| io(e, "écriture de", &p))?;
        let mut back = String::new();
        fs::File::open(&p).and_then(|mut f| f.read_to_string(&mut back)).map_err(|e| io(e, "relecture de", &p))?;
        if back != content {
            return Err(format!("relecture différente : {}", p.display()));
        }
        Ok(())
    })();
    let del = fs::remove_file(&p).map_err(|e| io(e, "suppression de", &p));
    r.and(del)
}

/// Sauvegardes `.kbak` du dossier, les plus récentes d'abord (d'après la date de l'en-tête, sinon le nom).
pub fn list(dir: &Path) -> Result<Vec<Listed>, String> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for name in file_names(dir)? {
        if !name.ends_with(&format!(".{}", kbak::EXTENSION)) || name.starts_with('.') {
            continue;
        }
        let p = dir.join(&name);
        let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let mut head = Vec::with_capacity(4200);
        let _ = fs::File::open(&p).and_then(|f| f.take(4200).read_to_end(&mut head));
        let h = kbak::read_header(&head).ok().map(|(h, _, _)| h);
        out.push(Listed {
            name,
            size,
            app: h.as_ref().map(|h| h.app.clone()),
            version: h.as_ref().map(|h| h.version.clone()),
            created: h.as_ref().map(|h| h.created.clone()),
            host: h.as_ref().map(|h| h.host.clone()),
        });
    }
    out.sort_by(|a, b| {
        let ka = a.created.as_deref().and_then(kbak::stamp).unwrap_or_default();
        let kb = b.created.as_deref().and_then(kbak::stamp).unwrap_or_default();
        kb.cmp(&ka).then_with(|| b.name.cmp(&a.name))
    });
    Ok(out)
}

/// Lit une sauvegarde du dossier (nom simple, sans chemin).
pub fn read(dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    if name.contains(['/', '\\']) || name.starts_with('.') || !name.ends_with(&format!(".{}", kbak::EXTENSION)) {
        return Err(format!("nom de fichier refusé : {name}"));
    }
    let p = dir.join(name);
    let len = fs::metadata(&p).map_err(|e| io(e, "lecture de", &p))?.len();
    if len > kbak::MAX_BYTES as u64 {
        return Err(kbak::Error::TooBig.to_string());
    }
    fs::read(&p).map_err(|e| io(e, "lecture de", &p))
}

// ---------------------------------------------------------------------------------------------------------------
// Phrase de passe gardée pour les sauvegardes planifiées (hors Windows : clé locale aléatoire ; Windows : DPAPI,
// dans l'appli Tauri)

/// Chiffre `plain` par AES-256-GCM avec `key` : `nonce (12) | chiffré + étiquette`.
pub fn seal(key: &[u8; 32], nonce: [u8; 12], plain: &[u8]) -> Result<Vec<u8>, String> {
    let aead = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    let ct = aead.encrypt(&nonce.into(), plain).map_err(|_| "chiffrement".to_string())?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Inverse de [`seal`].
pub fn unseal(key: &[u8; 32], sealed: &[u8]) -> Result<Vec<u8>, String> {
    if sealed.len() < 12 + 16 {
        return Err("phrase de passe gardée illisible".into());
    }
    let aead = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    let nonce: [u8; 12] = sealed[..12].try_into().map_err(|_| "nonce".to_string())?;
    aead.decrypt(&nonce.into(), &sealed[12..]).map_err(|_| "phrase de passe gardée illisible (clé locale changée ?)".to_string())
}

/// Écrit un fichier lisible par le seul utilisateur (0600 sous Unix).
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_file(path, bytes, true)
}
