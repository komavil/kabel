#!/usr/bin/env bash
# kabel — construit l'application installée (Tauri 2) et range les livrables dans dist/ :
#   kabel-<v>-windows-x64-setup.exe     installateur NSIS (par utilisateur, sans droits admin)
#   latest.json                         mise à jour intégrée : version, adresse et signature minisign de l'installateur
#   kabel-<v>-windows-x64-portable.zip  kabel.exe + dossier kabel-data/ (données à côté de l'exe)
#   kabel-<v>-android.apk               APK release signé (arm64-v8a + armeabi-v7a)
#   SHA256SUMS
# Construit sur Linux (compilation croisée Windows, SDK Android). Usage : bash scripts/build-app.sh [windows|android|tout]
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env-app.sh
QUOI="${1:-tout}"
V="$(node -p 'require("./src-tauri/tauri.conf.json").version')"
mkdir -p dist

if [[ "$QUOI" == windows || "$QUOI" == tout ]]; then
  # Compilation croisée MSVC : cargo-xwin (SDK Windows), clang-cl / lld-link / llvm-rc, NSIS (makensis).
  # Signature des mises à jour (createUpdaterArtifacts) : clé privée minisign hors dépôt (tauri signer generate) ;
  # la clé publique correspondante est dans tauri.conf.json (plugins.updater.pubkey).
  SIGN="${KABEL_SIGNING_DIR:-$HOME/.local/share/kabel-signing}"
  export TAURI_SIGNING_PRIVATE_KEY="$SIGN/updater.key"
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$(cat "$SIGN/updater.password")"; export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  R="--remap-path-prefix=$PWD=/kabel --remap-path-prefix=$HOME/.cargo/registry=/cargo/registry --remap-path-prefix=$HOME/.rustup=/rustup"
  CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="$R" npx tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc
  REL=src-tauri/target/x86_64-pc-windows-msvc/release
  cp "$REL/bundle/nsis/kabel_${V}_x64-setup.exe" "dist/kabel-${V}-windows-x64-setup.exe"
  cp "$REL/bundle/nsis/kabel_${V}_x64-setup.exe.sig" "dist/kabel-${V}-windows-x64-setup.exe.sig"
  python3 - "$V" "$REL/bundle/nsis/kabel_${V}_x64-setup.exe.sig" <<'PY'
import datetime, json, sys
v, sig = sys.argv[1], open(sys.argv[2]).read().strip()
json.dump({"version": v, "notes": f"kabel {v}", "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
           "platforms": {"windows-x86_64": {"signature": sig,
               "url": f"https://github.com/komavil/kabel/releases/download/v{v}/kabel-{v}-windows-x64-setup.exe"}}},
          open("dist/latest.json", "w"), indent=2)
PY
  P="$(mktemp -d)"
  mkdir -p "$P/kabel/kabel-data"
  cp "$REL/kabel.exe" "$P/kabel/kabel.exe"
  cat > "$P/kabel/LISEZMOI.txt" <<TXT
kabel ${V} — version portable Windows x64
Lancer kabel.exe. Les données (modèles personnels, historique, réglages) sont rangées dans le dossier
kabel-data posé à côté : copier le dossier kabel entier pour tout emporter (clé USB).
Supprimer kabel-data = données rangées dans %LOCALAPPDATA%\\io.github.gregoryrochevirt.kabel, comme la version installée.
Prérequis : runtime Microsoft Edge WebView2 (déjà présent sur Windows 10 et 11).
Imprimante : Niimbot D110 allumée, Bluetooth du PC activé, NE PAS l'appairer dans les réglages Windows ;
bouton « Connecter » puis choisir la D110 dans la liste.
TXT
  rm -f "dist/kabel-${V}-windows-x64-portable.zip"
  (cd "$P" && python3 -c "import shutil,sys;shutil.make_archive(sys.argv[1],'zip','.','kabel')" "$OLDPWD/dist/kabel-${V}-windows-x64-portable")
  rm -rf "$P"
fi

if [[ "$QUOI" == android || "$QUOI" == tout ]]; then
  # APK universel release (arm64 + armv7), signé par la clé hors dépôt (voir src-tauri/gen/android/app/build.gradle.kts).
  # chemins de build retirés des bibliothèques natives (emplacements de panique) : sinon le dossier local de la machine
  # de build se retrouve dans l'APK publié (vu en 2.2.0, arrêt du garde-fou de publication)
  R="--remap-path-prefix=$PWD=/kabel --remap-path-prefix=$HOME/.cargo/registry=/cargo/registry --remap-path-prefix=$HOME/.rustup=/rustup"
  CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="$R" CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS="$R" \
    npx tauri android build --apk --target aarch64 armv7
  APK=src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk
  apksigner verify "$APK"
  cp "$APK" "dist/kabel-${V}-android.apk"
fi

(cd dist && sha256sum kabel-"${V}"-* latest.json > SHA256SUMS && cat SHA256SUMS)
ls -l dist
