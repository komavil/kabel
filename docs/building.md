# kabel: build from source

## Architecture

| Path | What |
|---|---|
| `core/` | `kabel-core`: templates, formats, fields, series / CSV, QR, Code128, 1-bit renderer (tiny-skia + ab_glyph), i18n, and a sans-IO port of the Niimbot protocol (connection, heartbeat, D110 print task) — see `core/README.md` |
| `app/` | `kabel-app`: Leptos (CSR) interface, IndexedDB storage, Web Bluetooth through `web-sys`, Tauri IPC (`tauri-plugin-blec`, `maj_installer`, opener) through `wasm-bindgen`, service worker registration |
| `app/style.css`, `app/index.html`, `app/theme.js` | stylesheet (light and dark themes), page template, embedded SVG icon sprite; theme script loaded before first paint (system theme, Auto / Light / Dark selector under *About*) |
| `src-tauri/` | Tauri 2 shell for Windows / Android (Bluetooth plugin, update download and check `src/maj.rs` + `MajPlugin.kt` on Android, portable mode) |
| `scripts/build-web.sh` | builds the WebAssembly bundle into `build/` (cargo + wasm-bindgen, hashed file names, offline service worker) |
| `tools/docs/` | `ports_data.py` (network flows, single source) → `schema-ports.py` (shared `ports_schema.py` component) generates `docs/ports*.md`, `docs/ports.html`, `docs/images/ports-*.svg`, the in-app *Ports* view data and its stylesheet `app/ports.css`; `test_ports_schemas.py` checks every link and text |
| `docs/logo/` | kabel logo: sign for dark / light backgrounds (96 grid), redrawn 16 px version, icon variant, full logo with the name, `favicon.svg`, PNG 16–1024 and `kabel.ico`; the app icons (`public/icons/`, `src-tauri/icons/`, Android `mipmap-*`) are taken from it |

## Build

Requirements: Rust (stable) with the `wasm32-unknown-unknown` target, and the wasm-bindgen CLI at the exact version
pinned in `app/Cargo.toml`:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
cargo test --workspace                 # kabel-core + kabel-app
bash scripts/build-web.sh              # PWA in build/ (release); --debug for a fast build
bash scripts/dev-web.sh                # debug build served on http://localhost:5173
docker build -t kabel . && docker run -p 8080:8080 --read-only --tmpfs /tmp kabel
```

Docker image: static files served by nginx as a non-root user (port 8080), read-only root file system, health check
on `/health`, OCI labels (`org.opencontainers.image.*`, version from `--build-arg VERSION=<x.y.z>`). `Dockerfile`
builds everything from the sources. Update a container by rebuilding it.

The nginx CSP allows `'wasm-unsafe-eval'` (needed to instantiate WebAssembly; it does not allow `eval()`).

`scripts/build-app.sh [windows|android|tout]` cross-builds the Windows installer
(cargo-xwin, NSIS) and the Android APK (Android SDK / NDK, JDK 21) from Linux; Node is only needed for the Tauri
CLI (`npm ci`). Tool locations are set in `scripts/env-app.sh`. Android release signing reads a `keystore.properties`
outside the repository (path in `src-tauri/gen/android/app/build.gradle.kts`, or `KABEL_KEYSTORE_PROPERTIES`).
