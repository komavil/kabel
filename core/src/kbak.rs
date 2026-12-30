// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fichier de sauvegarde de l'application **`.kbak` v1** (norme commune des applis, `docs/norme-sauvegarde-applis.md`
//! du workspace), implémenté une seule fois ici : compilé en natif (appli Tauri : sauvegardes planifiées) et en
//! WebAssembly (PWA : export / import manuels).
//!
//! Octets, dans l'ordre :
//! 1. `KBAK1\n` (magique, 6 octets) ;
//! 2. en-tête JSON lisible sur **une ligne** terminée par `\n` :
//!    `{"format":1,"generation":1,"app":…,"version":…,"created":…,"host":…,"sha256":"<hex de l'archive tar.zst en clair>",
//!    "kdf":{"name":"scrypt","log_n":15,"r":8,"p":1,"salt":"<base64 16 octets>"},
//!    "cipher":{"name":"AES-256-GCM","nonce":"<base64 12 octets>"}}` ;
//! 3. le reste : l'archive **tar + zstd** chiffrée en AES-256-GCM (étiquette de 16 octets en fin), clé =
//!    scrypt(phrase de passe UTF-8, sel, N = 2^15, r = 8, p = 1, 32 octets), **AAD = la ligne d'en-tête exacte sans
//!    le `\n`** (en-tête non falsifiable) ;
//! 4. dans le tar : `manifest.json` en premier (`{"app","version","created","host","files":[{"path","size",
//!    "sha256"}]}`) puis les éléments sous `data/…`.
//!
//! Lecture ([`open`]) : magique, `app`, version ≤ version installée, déchiffrement (échec = phrase fausse ou fichier
//! altéré), sha256 de l'archive = en-tête, manifeste en tête et identique à l'en-tête, sha256 et taille de chaque
//! élément = manifeste, aucun élément hors manifeste.
//!
//! Sans E/S ni aléa : le sel et le nonce sont fournis par l'appelant (`crypto.getRandomValues` dans le navigateur,
//! `getrandom` dans l'appli installée), ce qui rend aussi les tests reproductibles.

use crate::i18n::Msg;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::Aes256Gcm;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::io::Read;

/// Magique du format v1.
pub const MAGIC: &[u8; 6] = b"KBAK1\n";
/// Extension des fichiers.
pub const EXTENSION: &str = "kbak";
/// Paramètres scrypt imposés par la norme (N = 2^15, r = 8, p = 1).
pub const LOG_N: u8 = 15;
/// `log_n` accepté à la lecture : celui de kabel (15) et celui du format commun récent (18).
pub const LOG_N_READ: [u8; 2] = [LOG_N, 18];
pub const SCRYPT_R: u32 = 8;
pub const SCRYPT_P: u32 = 1;
/// Taille maximale d'un fichier `.kbak` lu ou d'une archive décompressée (protection contre les fichiers piégés).
pub const MAX_BYTES: usize = 256 * 1024 * 1024;
/// Longueur maximale de la ligne d'en-tête.
const MAX_HEADER: usize = 4096;
/// Rétention par défaut (nombre de fichiers gardés par hôte).
pub const DEFAULT_RETENTION: usize = 14;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kdf {
    pub name: String,
    pub log_n: u8,
    pub r: u32,
    pub p: u32,
    pub salt: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cipher {
    pub name: String,
    pub nonce: String,
}

/// Génération des numéros de version, écrite dans l'en-tête. Les numéros sont repartis de 0.0.1-alpha : un fichier sans
/// ce champ (génération 0) vient d'une version d'avant et se restaure quel que soit son numéro.
pub const GENERATION: u32 = 1;

/// En-tête lisible (ligne 2 du fichier). Ordre des champs = ordre de la norme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub format: u32,
    /// Génération de la numérotation ([`GENERATION`]) ; absente = 0.
    #[serde(default)]
    pub generation: u32,
    pub app: String,
    pub version: String,
    pub created: String,
    pub host: String,
    pub sha256: String,
    pub kdf: Kdf,
    pub cipher: Cipher,
}

/// Élément de la sauvegarde (`data/…`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub data: Vec<u8>,
}

impl Entry {
    pub fn new(path: &str, data: impl Into<Vec<u8>>) -> Entry {
        Entry { path: path.to_string(), data: data.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// `manifest.json`, premier élément du tar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub app: String,
    pub version: String,
    pub created: String,
    pub host: String,
    pub files: Vec<FileInfo>,
}

/// Identité d'une sauvegarde à écrire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub app: String,
    pub version: String,
    /// Date ISO 8601 locale avec décalage (`2026-12-26T10:00:00+01:00`).
    pub created: String,
    pub host: String,
    /// Date de modification des éléments du tar (secondes Unix).
    pub mtime: u64,
}

/// Sauvegarde ouverte et vérifiée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub header: Header,
    pub manifest: Manifest,
    pub entries: Vec<Entry>,
}

impl Opened {
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.path == path)
    }
}

/// Erreur de lecture / écriture. [`Error::msg`] donne le texte traduisible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Les 6 premiers octets ne sont pas `KBAK1\n`.
    NotKbak,
    /// En-tête illisible ou non conforme (détail).
    BadHeader(String),
    /// Sauvegarde d'une autre application.
    WrongApp { found: String, expected: String },
    /// Sauvegarde d'une version plus récente que celle installée.
    TooNew { found: String, installed: String },
    /// Échec du déchiffrement : phrase de passe fausse ou fichier altéré.
    Decrypt,
    /// Empreinte de l'archive différente de celle de l'en-tête.
    ArchiveHash,
    /// Archive tar / zstd ou manifeste illisible (détail).
    BadArchive(String),
    /// Élément dont l'empreinte ou la taille ne correspond pas au manifeste.
    FileHash(String),
    /// Phrase de passe vide.
    EmptyPassphrase,
    /// Fichier trop gros.
    TooBig,
}

impl Error {
    pub fn msg(&self) -> Msg {
        match self {
            Error::NotKbak => Msg::new("Ce fichier n'est pas une sauvegarde kabel (.kbak)."),
            Error::BadHeader(d) => Msg::new("En-tête de sauvegarde invalide : {d}").with("d", d.as_str()),
            Error::WrongApp { found, expected } => {
                Msg::new("Sauvegarde de l'application « {found} », pas de « {expected} ».").with("found", found.as_str()).with("expected", expected.as_str())
            }
            Error::TooNew { found, installed } => Msg::new("Sauvegarde faite par la version {found}, plus récente que la version installée ({installed}) : mettez kabel à jour d'abord.")
                .with("found", found.as_str())
                .with("installed", installed.as_str()),
            Error::Decrypt => Msg::new("Déchiffrement impossible : phrase de passe fausse ou fichier altéré."),
            Error::ArchiveHash => Msg::new("Empreinte SHA-256 de l'archive différente de l'en-tête : fichier altéré."),
            Error::BadArchive(d) => Msg::new("Archive de sauvegarde illisible : {d}").with("d", d.as_str()),
            Error::FileHash(p) => Msg::new("Élément « {p} » altéré (empreinte SHA-256 différente du manifeste).").with("p", p.as_str()),
            Error::EmptyPassphrase => Msg::new("La phrase de passe est vide."),
            Error::TooBig => Msg::new("Fichier de sauvegarde trop gros."),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.msg().to_string())
    }
}

impl std::error::Error for Error {}

pub fn sha256_hex(data: &[u8]) -> String {
    let d = Sha256::digest(data);
    let mut s = String::with_capacity(64);
    for b in d.iter() {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn derive_key(passphrase: &str, salt: &[u8], log_n: u8) -> Result<[u8; 32], Error> {
    let params = scrypt::Params::new(log_n, SCRYPT_R, SCRYPT_P).map_err(|e| Error::BadHeader(e.to_string()))?;
    let mut key = [0u8; 32];
    scrypt::scrypt(passphrase.as_bytes(), salt, &params, &mut key).map_err(|e| Error::BadHeader(e.to_string()))?;
    Ok(key)
}

// ---------------------------------------------------------------------------------------------------------------
// tar (ustar) : écriture et lecture des fichiers réguliers seulement

fn octal(field: &mut [u8], v: u64) {
    let w = field.len() - 1;
    let s = format!("{v:0w$o}");
    field[..w].copy_from_slice(&s.as_bytes()[s.len() - w..]);
    field[w] = 0;
}

fn tar_header(path: &str, size: u64, mtime: u64) -> Result<[u8; 512], Error> {
    let name = path.as_bytes();
    if name.is_empty() || name.len() > 100 {
        return Err(Error::BadArchive(format!("nom trop long : {path}")));
    }
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name);
    octal(&mut h[100..108], 0o644);
    octal(&mut h[108..116], 0);
    octal(&mut h[116..124], 0);
    octal(&mut h[124..136], size);
    octal(&mut h[136..148], mtime);
    h[156] = b'0';
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[148..156].copy_from_slice(b"        ");
    let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
    let s = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(s.as_bytes());
    Ok(h)
}

fn tar_write(files: &[(&str, &[u8])], mtime: u64) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    for (path, data) in files {
        out.extend_from_slice(&tar_header(path, data.len() as u64, mtime)?);
        out.extend_from_slice(data);
        let pad = (512 - data.len() % 512) % 512;
        out.resize(out.len() + pad, 0);
    }
    out.resize(out.len() + 1024, 0);
    Ok(out)
}

fn parse_octal(field: &[u8]) -> Result<u64, Error> {
    let s: String = field.iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
    let s = s.trim();
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(s, 8).map_err(|_| Error::BadArchive("champ octal".into()))
}

/// Enregistrements d'un en-tête étendu PAX (`<longueur> <clé>=<valeur>\n`) : chemin et taille, le reste ignoré.
/// Les archives écrites par l'implémentation Python de référence (tarfile, format PAX) en portent un par fichier.
fn pax_records(mut d: &[u8]) -> Result<(Option<String>, Option<u64>), Error> {
    let bad = || Error::BadArchive("en-tête PAX".into());
    let (mut path, mut size) = (None, None);
    while !d.is_empty() && d[0] != 0 {
        let sp = d.iter().position(|&b| b == b' ').ok_or_else(bad)?;
        let len: usize = std::str::from_utf8(&d[..sp]).ok().and_then(|n| n.parse().ok()).ok_or_else(bad)?;
        if len <= sp + 1 || len > d.len() || d[len - 1] != b'\n' {
            return Err(bad());
        }
        let rec = &d[sp + 1..len - 1];
        let eq = rec.iter().position(|&b| b == b'=').ok_or_else(bad)?;
        let val = std::str::from_utf8(&rec[eq + 1..]).map_err(|_| bad())?;
        match &rec[..eq] {
            b"path" => path = Some(val.to_string()),
            b"size" => size = Some(val.parse().map_err(|_| bad())?),
            _ => {}
        }
        d = &d[len..];
    }
    Ok((path, size))
}

fn tar_read(tar: &[u8]) -> Result<Vec<Entry>, Error> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let (mut pax_path, mut pax_size) = (None, None);
    loop {
        let h = tar.get(pos..pos + 512).ok_or_else(|| Error::BadArchive("tar tronqué".into()))?;
        if h.iter().all(|&b| b == 0) {
            break;
        }
        let stored = parse_octal(&h[148..156])?;
        let sum: u64 = h.iter().enumerate().map(|(i, &b)| if (148..156).contains(&i) { 32 } else { u64::from(b) }).sum();
        if stored != sum {
            return Err(Error::BadArchive("somme de contrôle tar".into()));
        }
        if h[156] == b'x' || h[156] == b'g' {
            // en-tête étendu PAX : local (`x`, s'applique à l'élément suivant) ou global (`g`, ignoré)
            let size = usize::try_from(parse_octal(&h[124..136])?).map_err(|_| Error::TooBig)?;
            pos += 512;
            let data = tar.get(pos..pos.checked_add(size).ok_or(Error::TooBig)?).ok_or_else(|| Error::BadArchive("tar tronqué".into()))?;
            if h[156] == b'x' {
                (pax_path, pax_size) = pax_records(data)?;
            }
            pos += size.div_ceil(512) * 512;
            continue;
        }
        if h[156] != b'0' && h[156] != 0 {
            return Err(Error::BadArchive("élément tar non régulier".into()));
        }
        let name_end = h[..100].iter().position(|&b| b == 0).unwrap_or(100);
        let mut path = String::from_utf8(h[..name_end].to_vec()).map_err(|_| Error::BadArchive("nom tar".into()))?;
        let prefix_end = h[345..500].iter().position(|&b| b == 0).unwrap_or(155);
        if prefix_end > 0 {
            let prefix = String::from_utf8(h[345..345 + prefix_end].to_vec()).map_err(|_| Error::BadArchive("nom tar".into()))?;
            path = format!("{prefix}/{path}");
        }
        if let Some(p) = pax_path.take() {
            path = p;
        }
        let size = match pax_size.take() {
            Some(n) => usize::try_from(n).map_err(|_| Error::TooBig)?,
            None => usize::try_from(parse_octal(&h[124..136])?).map_err(|_| Error::TooBig)?,
        };
        pos += 512;
        let data = tar.get(pos..pos.checked_add(size).ok_or(Error::TooBig)?).ok_or_else(|| Error::BadArchive("tar tronqué".into()))?;
        out.push(Entry { path, data: data.to_vec() });
        pos += size.div_ceil(512) * 512;
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------
// écriture / lecture

/// Construit le fichier `.kbak` complet.
pub fn create(meta: &Meta, passphrase: &str, entries: &[Entry], salt: [u8; 16], nonce: [u8; 12]) -> Result<Vec<u8>, Error> {
    if passphrase.is_empty() {
        return Err(Error::EmptyPassphrase);
    }
    let manifest = Manifest {
        app: meta.app.clone(),
        version: meta.version.clone(),
        created: meta.created.clone(),
        host: meta.host.clone(),
        files: entries.iter().map(|e| FileInfo { path: e.path.clone(), size: e.data.len() as u64, sha256: sha256_hex(&e.data) }).collect(),
    };
    let manifest_json = serde_json::to_vec(&manifest).map_err(|e| Error::BadArchive(e.to_string()))?;
    let mut files: Vec<(&str, &[u8])> = vec![("manifest.json", &manifest_json)];
    for e in entries {
        if !e.path.starts_with("data/") {
            return Err(Error::BadArchive(format!("élément hors de data/ : {}", e.path)));
        }
        files.push((&e.path, &e.data));
    }
    let tar = tar_write(&files, meta.mtime)?;
    let zst = ruzstd::encoding::compress_to_vec(&tar[..], ruzstd::encoding::CompressionLevel::Fastest);
    let header = Header {
        format: 1,
        generation: GENERATION,
        app: meta.app.clone(),
        version: meta.version.clone(),
        created: meta.created.clone(),
        host: meta.host.clone(),
        sha256: sha256_hex(&zst),
        kdf: Kdf { name: "scrypt".into(), log_n: LOG_N, r: SCRYPT_R, p: SCRYPT_P, salt: B64.encode(salt) },
        cipher: Cipher { name: "AES-256-GCM".into(), nonce: B64.encode(nonce) },
    };
    let line = serde_json::to_string(&header).map_err(|e| Error::BadHeader(e.to_string()))?;
    let key = derive_key(passphrase, &salt, header.kdf.log_n)?;
    let aead = Aes256Gcm::new_from_slice(&key).map_err(|_| Error::Decrypt)?;
    let ct = aead
        .encrypt(&nonce.into(), Payload { msg: &zst, aad: line.as_bytes() })
        .map_err(|_| Error::BadArchive("chiffrement".into()))?;
    let mut out = Vec::with_capacity(MAGIC.len() + line.len() + 1 + ct.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(line.as_bytes());
    out.push(b'\n');
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Lit l'en-tête seul (sans phrase de passe) : (en-tête, octets exacts de la ligne sans `\n`, début du chiffré).
pub fn read_header(bytes: &[u8]) -> Result<(Header, &[u8], usize), Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooBig);
    }
    if bytes.len() < MAGIC.len() || &bytes[..MAGIC.len()] != MAGIC {
        return Err(Error::NotKbak);
    }
    let rest = &bytes[MAGIC.len()..];
    let end = rest.iter().take(MAX_HEADER).position(|&b| b == b'\n').ok_or_else(|| Error::BadHeader("ligne d'en-tête absente".into()))?;
    let line = &rest[..end];
    let header: Header = serde_json::from_slice(line).map_err(|e| Error::BadHeader(e.to_string()))?;
    if header.format != 1 {
        return Err(Error::BadHeader(format!("format {}", header.format)));
    }
    if header.kdf.name != "scrypt" || !LOG_N_READ.contains(&header.kdf.log_n) || header.kdf.r != SCRYPT_R || header.kdf.p != SCRYPT_P {
        return Err(Error::BadHeader("paramètres scrypt".into()));
    }
    if header.cipher.name != "AES-256-GCM" {
        return Err(Error::BadHeader(format!("chiffrement {}", header.cipher.name)));
    }
    Ok((header, line, MAGIC.len() + end + 1))
}

fn b64_exact<const N: usize>(s: &str, what: &str) -> Result<[u8; N], Error> {
    let v = B64.decode(s).map_err(|_| Error::BadHeader(what.into()))?;
    v.try_into().map_err(|_| Error::BadHeader(what.into()))
}

/// Déchiffre l'archive `tar.zst` en clair et vérifie son empreinte (sans contrôle d'application ni de version) :
/// sert à [`open`] et à vérifier qu'un fichier se relit avec les outils standards (`zstd -d | tar -t`).
pub fn decrypt_archive(bytes: &[u8], passphrase: &str) -> Result<(Header, Vec<u8>), Error> {
    let (header, line, start) = read_header(bytes)?;
    if passphrase.is_empty() {
        return Err(Error::EmptyPassphrase);
    }
    let salt: [u8; 16] = b64_exact(&header.kdf.salt, "sel")?;
    let nonce: [u8; 12] = b64_exact(&header.cipher.nonce, "nonce")?;
    let key = derive_key(passphrase, &salt, header.kdf.log_n)?;
    let aead = Aes256Gcm::new_from_slice(&key).map_err(|_| Error::Decrypt)?;
    let zst = aead.decrypt(&nonce.into(), Payload { msg: &bytes[start..], aad: line }).map_err(|_| Error::Decrypt)?;
    if sha256_hex(&zst) != header.sha256 {
        return Err(Error::ArchiveHash);
    }
    Ok((header, zst))
}

/// Ouvre et vérifie une sauvegarde de `app` pour une version installée `installed`.
pub fn open(bytes: &[u8], passphrase: &str, app: &str, installed: &str) -> Result<Opened, Error> {
    let (header, _, _) = read_header(bytes)?;
    if header.app != app {
        return Err(Error::WrongApp { found: header.app, expected: app.to_string() });
    }
    if header.generation > GENERATION {
        return Err(Error::BadHeader(format!("generation {}", header.generation)));
    }
    match compare_versions(&header.version, installed) {
        Some(Ordering::Greater) if header.generation == GENERATION => return Err(Error::TooNew { found: header.version, installed: installed.to_string() }),
        Some(_) => {}
        None => return Err(Error::BadHeader(format!("version {}", header.version))),
    }
    if passphrase.is_empty() {
        return Err(Error::EmptyPassphrase);
    }
    let (header, zst) = decrypt_archive(bytes, passphrase)?;
    let mut dec = ruzstd::decoding::StreamingDecoder::new(&zst[..]).map_err(|e| Error::BadArchive(e.to_string()))?;
    let mut tar = Vec::new();
    (&mut dec).take(MAX_BYTES as u64 + 1).read_to_end(&mut tar).map_err(|e| Error::BadArchive(e.to_string()))?;
    if tar.len() > MAX_BYTES {
        return Err(Error::TooBig);
    }
    let mut files = tar_read(&tar)?;
    if files.is_empty() || files[0].path != "manifest.json" {
        return Err(Error::BadArchive("manifest.json absent ou pas en premier".into()));
    }
    let manifest: Manifest = serde_json::from_slice(&files.remove(0).data).map_err(|e| Error::BadArchive(e.to_string()))?;
    if manifest.app != header.app || manifest.version != header.version || manifest.created != header.created || manifest.host != header.host {
        return Err(Error::BadArchive("manifeste différent de l'en-tête".into()));
    }
    if manifest.files.len() != files.len() {
        return Err(Error::BadArchive("éléments différents du manifeste".into()));
    }
    for (info, f) in manifest.files.iter().zip(files.iter()) {
        if info.path != f.path {
            return Err(Error::BadArchive(format!("élément inattendu : {}", f.path)));
        }
        if info.size != f.data.len() as u64 || info.sha256 != sha256_hex(&f.data) {
            return Err(Error::FileHash(f.path.clone()));
        }
    }
    Ok(Opened { header, manifest, entries: files })
}

// ---------------------------------------------------------------------------------------------------------------
// noms de fichiers, versions, rétention

/// Compare deux versions `X.Y.Z[-pré]` selon SemVer 2.0 (nombre de composants libre sans pré-version) ; `None` si
/// l'une est illisible.
pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    fn parse(v: &str) -> Option<Vec<u64>> {
        let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
        let parts: Option<Vec<u64>> = core.split('.').map(|p| p.parse::<u64>().ok()).collect();
        parts.filter(|p| !p.is_empty() && p.len() <= 4)
    }
    if let (Some(x), Some(y)) = (crate::maj::parse_version(a), crate::maj::parse_version(b)) {
        return Some(crate::maj::compare(&x, &y));
    }
    let (mut x, mut y) = (parse(a)?, parse(b)?);
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    Some(x.cmp(&y))
}

/// Nom d'hôte réduit à `[a-z0-9-]` (autres caractères → `-`), `poste` si vide.
pub fn sanitize_host(h: &str) -> String {
    let mut s: String = h.trim().chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-').chars().take(63).collect::<String>();
    if s.is_empty() {
        "poste".into()
    } else {
        s
    }
}

/// `AAAAMMJJ-HHMMSS` tiré d'une date ISO (`2026-12-26T10:00:00+01:00`).
pub fn stamp(created: &str) -> Option<String> {
    let d: String = created.get(0..10)?.chars().filter(char::is_ascii_digit).collect();
    let t: String = created.get(11..19)?.chars().filter(char::is_ascii_digit).collect();
    (d.len() == 8 && t.len() == 6).then(|| format!("{d}-{t}"))
}

/// `<appli>-<hôte>-<AAAAMMJJ-HHMMSS>-v<version>.kbak`.
pub fn file_name(app: &str, host: &str, created: &str, version: &str) -> Option<String> {
    Some(format!("{app}-{}-{}-v{version}.{EXTENSION}", sanitize_host(host), stamp(created)?))
}

/// Horodatage d'un nom de fichier de sauvegarde de `app` / `host` (`None` = autre fichier).
fn name_stamp<'a>(name: &'a str, app: &str, host: &str) -> Option<&'a str> {
    let rest = name.strip_prefix(&format!("{app}-{host}-"))?;
    if !name.ends_with(&format!(".{EXTENSION}")) {
        return None;
    }
    let st = rest.get(0..15)?;
    let ok = st.char_indices().all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() });
    (ok && rest[15..].starts_with("-v")).then_some(st)
}

/// Rétention : parmi `names` (contenu du dossier), fichiers de sauvegarde de `app` / `host` à supprimer pour n'en
/// garder que les `keep` plus récents (au moins 1). Les autres fichiers (autres hôtes, autres applis) ne sont jamais
/// proposés.
pub fn retention_victims(names: &[String], app: &str, host: &str, keep: usize) -> Vec<String> {
    let host = sanitize_host(host);
    let mut ours: Vec<(&str, &String)> = names.iter().filter_map(|n| name_stamp(n, app, &host).map(|s| (s, n))).collect();
    ours.sort_by(|a, b| b.0.cmp(a.0).then_with(|| b.1.cmp(a.1)));
    ours.into_iter().skip(keep.max(1)).map(|(_, n)| n.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tar_header_checksum() {
        let t = tar_write(&[("data/a.json", b"{}")], 1_700_000_000).unwrap();
        assert_eq!(t.len(), 512 + 512 + 1024);
        let e = tar_read(&t).unwrap();
        assert_eq!(e, vec![Entry::new("data/a.json", b"{}".to_vec())]);
    }

    #[test]
    fn versions() {
        assert_eq!(compare_versions("2.1.0", "2.2.0"), Some(Ordering::Less));
        assert_eq!(compare_versions("2.2", "2.2.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("10.0.0", "9.9.9"), Some(Ordering::Greater));
        assert_eq!(compare_versions("x", "1"), None);
        assert_eq!(compare_versions("0.0.1-alpha", "0.0.1-alpha"), Some(Ordering::Equal));
        assert_eq!(compare_versions("0.0.1-alpha", "0.0.1"), Some(Ordering::Less));
        assert_eq!(compare_versions("0.0.2-alpha", "0.0.1-alpha"), Some(Ordering::Greater));
    }

    #[test]
    fn stamps() {
        assert_eq!(stamp("2026-12-26T10:05:09+01:00").as_deref(), Some("20261226-100509"));
        assert_eq!(file_name("kabel", "PC Bureau_01", "2026-12-26T10:05:09+01:00", "2.2.0").as_deref(), Some("kabel-pc-bureau-01-20261226-100509-v2.2.0.kbak"));
        assert_eq!(stamp("2026"), None);
    }
}
