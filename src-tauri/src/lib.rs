// SPDX-License-Identifier: AGPL-3.0-or-later
//! kabel, application installée (Windows, Android).
//!
//! L'interface est la même que la PWA (dossier `build/` produit par Vite, embarqué dans le binaire) ;
//! seul le transport Bluetooth change : plugin `tauri-plugin-blec` à la place de Web Bluetooth,
//! absent de WebView2 et de la WebView Android.

mod backup;
mod maj;

use tauri::{WebviewUrl, WebviewWindowBuilder};

/// Version portable (Windows) : si un dossier `kabel-data` est posé à côté de l'exécutable, les données
/// (modèles personnels, historique, réglages : IndexedDB et localStorage de WebView2) y sont rangées au lieu
/// de `%LOCALAPPDATA%\io.github.gregoryrochevirt.kabel`.
#[cfg(desktop)]
pub(crate) fn portable_data_dir() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join("kabel-data");
    dir.is_dir().then_some(dir)
}

/// Façon de mettre l'appli à jour, lue par l'interface (app/src/update.rs, section Mise à jour) :
/// « installee » = Windows installé (installateur vérifié puis lancé en silence, relance : maj.rs),
/// « portable » = zip portable (l'installateur écrirait ailleurs : on ouvre la page de la version),
/// « android » = APK téléchargé et vérifié, puis ouvert par l'installateur d'Android (maj.rs, MajPlugin.kt).
#[tauri::command]
fn mode_maj() -> &'static str {
    #[cfg(desktop)]
    {
        if portable_data_dir().is_some() {
            "portable"
        } else {
            "installee"
        }
    }
    #[cfg(mobile)]
    {
        "android"
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_blec::init()).plugin(tauri_plugin_opener::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(maj::plugin());
    builder
        .invoke_handler(tauri::generate_handler![
            mode_maj,
            maj::maj_installer,
            backup::backup_info,
            backup::backup_set_config,
            backup::backup_set_passphrase,
            backup::backup_test,
            backup::backup_run,
            backup::backup_list,
            backup::backup_read,
            backup::backup_restore_config
        ])
        .setup(|app| {
            #[cfg(desktop)]
            {
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
                app.handle().plugin(tauri_plugin_process::init())?;
            }
            #[allow(unused_mut)]
            let mut window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default());
            #[cfg(desktop)]
            {
                window = window
                    .title("kabel")
                    .inner_size(1180.0, 820.0)
                    .min_inner_size(380.0, 520.0);
                if let Some(dir) = portable_data_dir() {
                    window = window.data_directory(dir);
                }
            }
            window.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("kabel : démarrage impossible");
}
