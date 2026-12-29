// SPDX-License-Identifier: AGPL-3.0-or-later
//! « Télécharger et installer » de l'appli installée (section Mise à jour de l'interface).
//!
//! - Windows installé : plugin updater (`latest.json` de la dernière version GitHub) ; l'installateur NSIS est
//!   téléchargé et sa signature minisign vérifiée par le plugin (clé publique de `tauri.conf.json`), puis son
//!   empreinte SHA-256 est comparée à `SHA256SUMS` de la même release ; ensuite l'installateur est lancé en
//!   mode silencieux (`/S`, `installMode: quiet`), kabel se ferme et l'installateur le relance (`/R`).
//! - Android : l'APK et `SHA256SUMS` de la release sont téléchargés par le module Kotlin `MajPlugin`
//!   (dossier cache de l'appli), l'empreinte est comparée ici, puis l'APK est ouvert par l'installateur d'Android
//!   (l'utilisateur confirme ; Android exige l'accord « installer des applis inconnues » pour kabel).
//!
//! Adresses construites ici à partir du numéro de version contrôlé (`kabel_core::maj::download_url`) : seulement
//! `https://github.com/komavil/kabel/releases/download/v<version>/…`. Aucune donnée de l'utilisateur
//! n'est envoyée. Erreurs renvoyées en JSON `{"cle": "<texte français>", "p": {…}}`, traduites par l'interface.

use kabel_core::maj::{self, Mode};
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::AppHandle;

fn err(cle: &str, p: Value) -> String {
    json!({ "cle": cle, "p": p }).to_string()
}

fn refus(r: maj::Refus) -> String {
    let (c, p) = r.cle();
    let p: serde_json::Map<String, Value> = p.into_iter().map(|(k, v)| (k.to_string(), Value::String(v))).collect();
    err(c, Value::Object(p))
}

fn version_ok(v: &str) -> Result<(), String> {
    if maj::parse_version(v).is_some() && maj::is_safe_name(v) {
        Ok(())
    } else {
        Err(err("Numéro de version refusé : {v}", json!({ "v": v })))
    }
}

// -------------------------------------------------------------------------------------------- Windows / bureau ---

#[cfg(desktop)]
fn client() -> Result<reqwest::Client, String> {
    // même fournisseur TLS que le plugin updater (ring)
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    const HOSTS: [&str; 4] = ["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com", "api.github.com"];
    let policy = reqwest::redirect::Policy::custom(|a| {
        let ok = a.url().scheme() == "https" && a.url().host_str().is_some_and(|h| HOSTS.contains(&h));
        if !ok || a.previous().len() > 5 {
            a.error("redirection refusée")
        } else {
            a.follow()
        }
    });
    reqwest::Client::builder()
        .redirect(policy)
        .user_agent(concat!("kabel/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| err("Réseau : {e}", json!({ "e": e.to_string() })))
}

/// `SHA256SUMS` de la release `version` (texte, taille bornée).
#[cfg(desktop)]
async fn sums_windows(version: &str) -> Result<String, String> {
    let url = maj::download_url(version, "SHA256SUMS").ok_or_else(|| err("Numéro de version refusé : {v}", json!({ "v": version })))?;
    let r = client()?.get(&url).send().await.map_err(|e| err("Réseau : {e}", json!({ "e": e.to_string() })))?;
    if !r.status().is_success() {
        return Err(err("SHA256SUMS absent de la release (HTTP {c}) : installation refusée.", json!({ "c": r.status().as_u16() })));
    }
    let b = r.bytes().await.map_err(|e| err("Réseau : {e}", json!({ "e": e.to_string() })))?;
    if b.len() as u64 > maj::MAX_SUMS {
        return Err(err("SHA256SUMS trop gros : installation refusée.", json!({})));
    }
    Ok(String::from_utf8_lossy(&b).into_owned())
}

#[cfg(desktop)]
#[tauri::command]
pub async fn maj_installer(app: AppHandle, version: String, on_event: Channel<Value>) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;
    version_ok(&version)?;
    if crate::portable_data_dir().is_some() {
        return Err(err("Version portable : téléchargez le zip depuis la page de la version.", json!({})));
    }
    let name = maj::asset_name(Mode::Installee, &version).unwrap_or_default();
    let updater = app.updater().map_err(|e| err("Mise à jour : {e}", json!({ "e": e.to_string() })))?;
    let update = updater
        .check()
        .await
        .map_err(|e| err("Mise à jour : {e}", json!({ "e": e.to_string() })))?
        .ok_or_else(|| err("latest.json ne propose pas de version plus récente.", json!({})))?;
    if update.version != version {
        return Err(err("latest.json propose la version {a} au lieu de {v} : réessayez plus tard.", json!({ "a": update.version, "v": version })));
    }
    let sums = sums_windows(&version).await?;
    // fichier absent de SHA256SUMS : refus avant de télécharger
    maj::sum_for(&sums, &name).ok_or_else(|| refus(maj::Refus::Absent(name.clone())))?;
    let _ = on_event.send(json!({ "etape": "telechargement", "recu": 0, "total": 0 }));
    let mut recu: u64 = 0;
    let ev = on_event.clone();
    // signature minisign vérifiée par le plugin avant de rendre les octets
    let bytes = update
        .download(
            move |n, total| {
                recu += n as u64;
                let _ = ev.send(json!({ "etape": "telechargement", "recu": recu, "total": total.unwrap_or(0) }));
            },
            || {},
        )
        .await
        .map_err(|e| err("Téléchargement ou signature refusés : {e}", json!({ "e": e.to_string() })))?;
    let _ = on_event.send(json!({ "etape": "verification" }));
    maj::verify(&sums, &name, &bytes).map_err(refus)?;
    let _ = on_event.send(json!({ "etape": "installation" }));
    // lance l'installateur (/S /UPDATE /R) puis ferme kabel (Windows) ; ne revient qu'en cas d'erreur
    update.install(bytes).map_err(|e| err("Installateur : {e}", json!({ "e": e.to_string() })))?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------- Android ---

#[cfg(target_os = "android")]
pub struct MajAndroid(pub tauri::plugin::PluginHandle<tauri::Wry>);

/// Module Kotlin `MajPlugin` (gen/android/…/MajPlugin.kt) : téléchargement, lecture de texte, installation d'APK.
#[cfg(target_os = "android")]
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri::Manager;
    tauri::plugin::Builder::new("kabelmaj")
        .setup(|app, api| {
            let h = api.register_android_plugin("io.github.gregoryrochevirt.kabel", "MajPlugin")?;
            app.manage(MajAndroid(h));
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct Fichier {
    path: String,
    sha256: String,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct Texte {
    text: String,
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn maj_installer(app: AppHandle, version: String, on_event: Channel<Value>) -> Result<(), String> {
    use tauri::Manager;
    version_ok(&version)?;
    let h = &app.state::<MajAndroid>().0;
    let kt = |e: tauri::plugin::mobile::PluginInvokeError| err("Android : {e}", json!({ "e": e.to_string() }));
    let name = maj::asset_name(Mode::Android, &version).unwrap_or_default();
    let apk_url = maj::download_url(&version, &name).unwrap_or_default();
    let sums_url = maj::download_url(&version, "SHA256SUMS").unwrap_or_default();
    let sums: Texte = h.run_mobile_plugin_async("text", json!({ "url": sums_url, "max": maj::MAX_SUMS })).await.map_err(kt)?;
    maj::sum_for(&sums.text, &name).ok_or_else(|| refus(maj::Refus::Absent(name.clone())))?;
    let _ = on_event.send(json!({ "etape": "telechargement", "recu": 0, "total": 0 }));
    let f: Fichier = h.run_mobile_plugin_async("download", json!({ "url": apk_url, "name": name, "max": maj::MAX_SIZE })).await.map_err(kt)?;
    let _ = on_event.send(json!({ "etape": "verification" }));
    if let Err(r) = maj::verify_hex(&sums.text, &name, &f.sha256) {
        let _: Value = h.run_mobile_plugin_async("delete", json!({ "path": f.path })).await.unwrap_or(Value::Null);
        return Err(refus(r));
    }
    let _ = on_event.send(json!({ "etape": "installation" }));
    // ouvre l'installateur d'Android (confirmation de l'utilisateur) ; renvoie {"permission": true} si Android
    // demande d'abord l'accord « installer des applis inconnues » (réglage ouvert, réessayer ensuite)
    let r: Value = h.run_mobile_plugin_async("install", json!({ "path": f.path })).await.map_err(kt)?;
    if r.get("permission").and_then(Value::as_bool) == Some(true) {
        return Err(err("Autorisez kabel à installer des applications (réglage ouvert), puis touchez de nouveau « Télécharger et installer ».", json!({})));
    }
    Ok(())
}

#[cfg(not(any(desktop, target_os = "android")))]
#[tauri::command]
pub async fn maj_installer(_app: AppHandle, version: String, _on_event: Channel<Value>) -> Result<(), String> {
    version_ok(&version)?;
    Err(err("Installation non prise en charge sur ce système.", json!({})))
}
