// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sauvegarde de l'application (appli installée) : commandes appelées par l'interface.
//!
//! L'interface (WASM) rassemble tout l'état de kabel (IndexedDB et localStorage de la WebView, lot en cours) et le
//! passe à [`backup_run`] ; ici on y ajoute les réglages de la sauvegarde planifiée, on chiffre le fichier `.kbak` v1
//! (kabel-core) avec la phrase de passe gardée, on l'écrit dans la destination (dossier local, partage SMB monté ou
//! chemin UNC Windows, NFS monté) puis on applique la rétention. La phrase de passe gardée ne repasse jamais vers
//! l'interface : chiffrée par DPAPI (compte Windows) sous Windows, par une clé aléatoire locale (fichier 0600 dans
//! le dossier privé de l'appli) ailleurs (Android, Linux).

use kabel_core::appbackup::{self, Config, Listed, Status};
use kabel_core::kbak::{self, Entry, Meta};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

const APP: &str = "kabel";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const SECRET_FILE: &str = "backup-secret.bin";
#[cfg(not(windows))]
const KEY_FILE: &str = "backup-key.bin";

/// Une seule sauvegarde ou restauration à la fois.
static BUSY: Mutex<()> = Mutex::new(());

/// Élément texte passé par l'interface (tous les éléments de kabel sont du JSON UTF-8).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TextEntry {
    pub path: String,
    pub text: String,
}

#[derive(Serialize)]
pub struct Info {
    config: Config,
    status: Status,
    /// Dossier utilisé quand `config.dir` est vide.
    default_dir: String,
    /// Dossier réellement utilisé.
    dir: String,
    host: String,
    has_passphrase: bool,
    /// « windows », « android », « linux », « macos ».
    platform: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
pub struct RunResult {
    file: String,
    name: String,
    removed: Vec<String>,
    size: usize,
}

fn platform() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// Nom du poste (nom de fichier de la sauvegarde) : `COMPUTERNAME` sous Windows, `/etc/hostname` sous Linux.
fn host() -> String {
    #[cfg(windows)]
    let h = std::env::var("COMPUTERNAME").unwrap_or_default();
    #[cfg(target_os = "android")]
    let h = String::from("android");
    #[cfg(all(not(windows), not(target_os = "android")))]
    let h = std::fs::read_to_string("/etc/hostname").ok().or_else(|| std::env::var("HOSTNAME").ok()).unwrap_or_default();
    kbak::sanitize_host(&h)
}

fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    #[cfg(desktop)]
    if let Some(d) = crate::portable_data_dir() {
        return Ok(d);
    }
    app.path().app_config_dir().map_err(|e| e.to_string())
}

fn default_dir(app: &AppHandle) -> Result<PathBuf, String> {
    #[cfg(desktop)]
    if let Some(d) = crate::portable_data_dir() {
        if let Some(p) = d.parent() {
            return Ok(p.join("kabel-backups"));
        }
    }
    match app.path().document_dir() {
        Ok(d) => Ok(d.join("kabel-backups")),
        Err(_) => app.path().app_data_dir().map(|d| d.join("backups")).map_err(|e| e.to_string()),
    }
}

fn load_config(app: &AppHandle) -> Result<Config, String> {
    Ok(appbackup::load_json::<Config>(&config_dir(app)?.join(appbackup::CONFIG_FILE)).normalized())
}

fn dest(app: &AppHandle, c: &Config) -> Result<PathBuf, String> {
    if c.dir.is_empty() {
        default_dir(app)
    } else {
        Ok(PathBuf::from(&c.dir))
    }
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| format!("aléa : {e}"))?;
    Ok(b)
}

// ---------------------------------------------------------------------------------------------------------------
// phrase de passe gardée

#[cfg(windows)]
mod protect {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY : tampon alloué par DPAPI (LocalAlloc), de cbData octets, libéré juste après la copie.
        unsafe {
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData.cast());
            v
        }
    }

    /// DPAPI, portée « utilisateur courant » : seul ce compte Windows sur ce PC peut le déchiffrer.
    pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
        let inp = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY : pointeurs valides pendant l'appel, sortie libérée par `take`.
        let ok = unsafe { CryptProtectData(&inp, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
        if ok == 0 {
            return Err(format!("DPAPI : {}", std::io::Error::last_os_error()));
        }
        Ok(take(out))
    }

    pub fn unprotect(blob: &[u8]) -> Result<Vec<u8>, String> {
        let inp = CRYPT_INTEGER_BLOB { cbData: blob.len() as u32, pbData: blob.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY : comme `protect`.
        let ok = unsafe { CryptUnprotectData(&inp, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
        if ok == 0 {
            return Err(format!("DPAPI : {}", std::io::Error::last_os_error()));
        }
        Ok(take(out))
    }
}

#[cfg(windows)]
fn seal_passphrase(_dir: &std::path::Path, p: &str) -> Result<Vec<u8>, String> {
    protect::protect(p.as_bytes())
}

#[cfg(windows)]
fn unseal_passphrase(_dir: &std::path::Path, blob: &[u8]) -> Result<Vec<u8>, String> {
    protect::unprotect(blob)
}

#[cfg(not(windows))]
fn local_key(dir: &std::path::Path, create: bool) -> Result<[u8; 32], String> {
    let p = dir.join(KEY_FILE);
    if let Ok(b) = std::fs::read(&p) {
        if let Ok(k) = <[u8; 32]>::try_from(b.as_slice()) {
            return Ok(k);
        }
    }
    if !create {
        return Err("clé locale de la phrase de passe absente".into());
    }
    let k = random::<32>()?;
    appbackup::write_private(&p, &k)?;
    Ok(k)
}

#[cfg(not(windows))]
fn seal_passphrase(dir: &std::path::Path, p: &str) -> Result<Vec<u8>, String> {
    appbackup::seal(&local_key(dir, true)?, random::<12>()?, p.as_bytes())
}

#[cfg(not(windows))]
fn unseal_passphrase(dir: &std::path::Path, blob: &[u8]) -> Result<Vec<u8>, String> {
    appbackup::unseal(&local_key(dir, false)?, blob)
}

fn stored_passphrase(app: &AppHandle) -> Result<Option<String>, String> {
    let dir = config_dir(app)?;
    let Ok(blob) = std::fs::read(dir.join(SECRET_FILE)) else { return Ok(None) };
    let plain = unseal_passphrase(&dir, &blob)?;
    String::from_utf8(plain).map(Some).map_err(|_| "phrase de passe gardée illisible".into())
}

fn passphrase_or_stored(app: &AppHandle, given: Option<String>) -> Result<String, String> {
    match given.filter(|p| !p.is_empty()) {
        Some(p) => Ok(p),
        None => stored_passphrase(app)?.ok_or_else(|| "aucune phrase de passe enregistrée pour les sauvegardes planifiées".to_string()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// commandes

#[tauri::command]
pub fn backup_info(app: AppHandle) -> Result<Info, String> {
    let dir = config_dir(&app)?;
    let config = load_config(&app)?;
    let status = appbackup::load_json::<Status>(&dir.join(appbackup::STATUS_FILE));
    Ok(Info {
        dir: dest(&app, &config)?.display().to_string(),
        default_dir: default_dir(&app)?.display().to_string(),
        config,
        status,
        host: host(),
        has_passphrase: dir.join(SECRET_FILE).is_file(),
        platform: platform(),
        version: VERSION,
    })
}

#[tauri::command]
pub fn backup_set_config(app: AppHandle, config: Config) -> Result<(), String> {
    appbackup::save_json(&config_dir(&app)?.join(appbackup::CONFIG_FILE), &config.normalized())
}

/// Enregistre (chiffrée) la phrase de passe des sauvegardes planifiées ; vide = l'oublier.
#[tauri::command]
pub fn backup_set_passphrase(app: AppHandle, passphrase: String) -> Result<(), String> {
    let dir = config_dir(&app)?;
    let p = dir.join(SECRET_FILE);
    if passphrase.is_empty() {
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let blob = seal_passphrase(&dir, &passphrase)?;
    appbackup::write_private(&p, &blob)
}

#[tauri::command]
pub async fn backup_test(app: AppHandle, dir: String) -> Result<String, String> {
    let d = if dir.trim().is_empty() { default_dir(&app)? } else { PathBuf::from(dir.trim()) };
    let nonce: String = random::<6>()?.iter().map(|b| format!("{b:02x}")).collect();
    tauri::async_runtime::spawn_blocking(move || appbackup::test_destination(&d, &nonce).map(|_| d.display().to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// Écrit une sauvegarde complète. `passphrase` vide = phrase gardée ; `created` = date locale ISO de l'interface ;
/// `prune` = appliquer la rétention (faux pour la sauvegarde préalable à une restauration : elle ne doit pas
/// supprimer la sauvegarde qu'on est en train de restaurer).
#[tauri::command]
pub async fn backup_run(app: AppHandle, entries: Vec<TextEntry>, created: String, passphrase: Option<String>, prune: Option<bool>) -> Result<RunResult, String> {
    let cfg_dir = config_dir(&app)?;
    let config = load_config(&app)?;
    let dir = dest(&app, &config)?;
    let pass = passphrase_or_stored(&app, passphrase);
    let res = tauri::async_runtime::spawn_blocking(move || {
        let _guard = BUSY.try_lock().map_err(|_| "une sauvegarde est déjà en cours".to_string())?;
        let pass = pass?;
        let h = host();
        let mut list: Vec<Entry> = entries.into_iter().filter(|e| e.path != appbackup::CONFIG_ENTRY).map(|e| Entry::new(&e.path, e.text.into_bytes())).collect();
        list.push(Entry::new(appbackup::CONFIG_ENTRY, serde_json::to_vec_pretty(&config).map_err(|e| e.to_string())?));
        let mtime = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let meta = Meta { app: APP.into(), version: VERSION.into(), created: created.clone(), host: h.clone(), mtime };
        let bytes = kbak::create(&meta, &pass, &list, random::<16>()?, random::<12>()?).map_err(|e| e.to_string())?;
        let name = kbak::file_name(APP, &h, &created, VERSION).ok_or_else(|| format!("date invalide : {created}"))?;
        let keep = if prune.unwrap_or(true) { config.retention } else { usize::MAX };
        let (path, removed) = appbackup::store(&dir, &name, &bytes, APP, &h, keep)?;
        Ok::<_, String>((RunResult { file: path.display().to_string(), name, removed, size: bytes.len() }, created))
    })
    .await
    .map_err(|e| e.to_string())?;
    let status_path = cfg_dir.join(appbackup::STATUS_FILE);
    let mut st = appbackup::load_json::<Status>(&status_path);
    match res {
        Ok((r, created)) => {
            st.last_ok = Some(created);
            st.last_file = Some(r.file.clone());
            st.last_error = None;
            st.last_error_at = None;
            appbackup::save_json(&status_path, &st)?;
            Ok(r)
        }
        Err(e) => {
            st.last_error = Some(e.clone());
            st.last_error_at = Some(now_utc_iso());
            let _ = appbackup::save_json(&status_path, &st);
            Err(e)
        }
    }
}

/// Date UTC ISO (dernier échec), sans dépendance de fuseau.
fn now_utc_iso() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    // jours depuis 1970-01-01 → date civile (algorithme de H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[tauri::command]
pub async fn backup_list(app: AppHandle) -> Result<Vec<Listed>, String> {
    let config = load_config(&app)?;
    let dir = dest(&app, &config)?;
    tauri::async_runtime::spawn_blocking(move || appbackup::list(&dir)).await.map_err(|e| e.to_string())?
}

/// Contenu d'une sauvegarde de la destination (base64), ouverte et vérifiée par l'interface avec la phrase de passe
/// saisie (contrôles d'appli, de version et d'intégrité de kabel-core, messages traduits).
#[tauri::command]
pub async fn backup_read(app: AppHandle, name: String) -> Result<String, String> {
    use base64::Engine;
    let config = load_config(&app)?;
    let dir = dest(&app, &config)?;
    tauri::async_runtime::spawn_blocking(move || appbackup::read(&dir, &name).map(|b| base64::engine::general_purpose::STANDARD.encode(b)))
        .await
        .map_err(|e| e.to_string())?
}

/// Restaure les réglages de la sauvegarde planifiée (élément `data/backup-settings.json`) ; la phrase de passe
/// gardée sur ce poste n'est pas touchée.
#[tauri::command]
pub fn backup_restore_config(app: AppHandle, text: String) -> Result<(), String> {
    let c: Config = serde_json::from_str(&text).map_err(|e| format!("{} : {e}", appbackup::CONFIG_ENTRY))?;
    backup_set_config(app, c)
}

#[cfg(test)]
mod tests {
    #[test]
    fn date_utc() {
        assert_eq!(super::now_utc_iso().len(), 20);
    }
}
