#!/usr/bin/env bash
# kabel 2.0 — construit l'interface web (Rust → WebAssembly, Leptos) dans build/ :
#   build/index.html                 page (modèle app/index.html, sans script en ligne : CSP script-src 'self')
#   build/assets/kabel-<h>.js        colle JavaScript générée par wasm-bindgen (--target web)
#   build/assets/kabel-<h>_bg.wasm   l'appli (kabel-app + kabel-core)
#   build/assets/boot-<h>.js         charge le module WebAssembly
#   build/assets/theme-<h>.js        thème clair / sombre posé avant le premier rendu (app/theme.js)
#   build/assets/style-<h>.css       feuille de style (charte de la maquette docs/ui/maquette/)
#   build/assets/ports-<h>.css       styles de la vue Ports (app/ports.css, généré par tools/docs/schema-ports.py)
#   build/manifest.webmanifest, build/icons/   PWA
#   build/sw.js                      service worker hors ligne (précache de tous les fichiers, cache kabel-<hash>)
# Sert à la PWA (Dockerfile) comme à l'appli Tauri (frontendDist = ../build).
# Prérequis : rustup target add wasm32-unknown-unknown ; cargo install wasm-bindgen-cli --version 0.2.130
# (doit être la version de wasm-bindgen fixée dans app/Cargo.toml). Pas de Trunk : ce script le remplace.
# Usage : bash scripts/build-web.sh [--debug]
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

PROFIL=release
FLAG=--release
if [[ "${1:-}" == --debug ]]; then PROFIL=debug; FLAG=; fi

WB_VOULU="$(sed -n 's/^wasm-bindgen = "=\([0-9.]*\)".*/\1/p' app/Cargo.toml)"
WB_LA="$(wasm-bindgen --version | awk '{print $2}')"
if [[ "$WB_VOULU" != "$WB_LA" ]]; then
  echo "wasm-bindgen $WB_LA installé, $WB_VOULU attendu : cargo install wasm-bindgen-cli --version $WB_VOULU" >&2
  exit 1
fi

cargo build $FLAG -p kabel-app --target wasm32-unknown-unknown

OUT=build
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
wasm-bindgen --target web --no-typescript --out-dir "$TMP" --out-name kabel \
  "target/wasm32-unknown-unknown/$PROFIL/kabel_app.wasm"

h() { sha256sum "$1" | cut -c1-10; }

rm -rf "$OUT"
mkdir -p "$OUT/assets" "$OUT/icons"
HW="$(h "$TMP/kabel_bg.wasm")"
WASM="kabel-${HW}_bg.wasm"
cp "$TMP/kabel_bg.wasm" "$OUT/assets/$WASM"
HJ="$(h "$TMP/kabel.js")"
JS="kabel-${HJ}.js"
cp "$TMP/kabel.js" "$OUT/assets/$JS"
cat > "$TMP/boot.js" <<JS
// Généré par scripts/build-web.sh — charge l'interface kabel (WebAssembly).
import init from "./${JS}";
init({ module_or_path: new URL("./${WASM}", import.meta.url) }).catch((e) => {
  const b = document.getElementById("boot");
  if (b) b.textContent = "kabel : " + e;
  throw e;
});
JS
BOOT="boot-$(h "$TMP/boot.js").js"
cp "$TMP/boot.js" "$OUT/assets/$BOOT"
THEME="theme-$(h app/theme.js).js"
cp app/theme.js "$OUT/assets/$THEME"
CSS="style-$(h app/style.css).css"
cp app/style.css "$OUT/assets/$CSS"
PCSS="ports-$(h app/ports.css).css"
cp app/ports.css "$OUT/assets/$PCSS"

sed -e "s#%THEME%#assets/$THEME#" -e "s#%CSS%#assets/$CSS#" -e "s#%PORTSCSS%#assets/$PCSS#" -e "s#%JS%#assets/$JS#" -e "s#%BOOT%#assets/$BOOT#" app/index.html > "$OUT/index.html"
cp public/manifest.webmanifest "$OUT/"
cp public/icons/* "$OUT/icons/"

# Service worker : même logique que kabel 1.x (vite.config.ts) — précache de la liste exacte des fichiers,
# cache nommé d'après leur contenu (nouveau build = nouveau cache, l'ancien est purgé).
FICHIERS=()
while IFS= read -r f; do FICHIERS+=("$f"); done < <(cd "$OUT" && find . -type f ! -name sw.js | sed 's#^\./##' | LC_ALL=C sort)
VERSION="$(cd "$OUT" && for f in "${FICHIERS[@]}"; do printf '%s\n' "$f"; cat "$f"; done | sha256sum | cut -c1-12)"
LISTE='"./"'
for f in "${FICHIERS[@]}"; do
  [[ "$f" == index.html ]] && continue
  LISTE="$LISTE,\"./$f\""
done
cat > "$OUT/sw.js" <<SW
// Généré par scripts/build-web.sh — ne pas modifier.
const CACHE = "kabel-${VERSION}";
const PRECACHE = [${LISTE}];
self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(PRECACHE.map((u) => new Request(u, { credentials: "same-origin" })))).then(() => self.skipWaiting()));
});
self.addEventListener("activate", (e) => {
  e.waitUntil(caches.keys().then((ks) => Promise.all(ks.filter((k) => k.startsWith("kabel-") && k !== CACHE).map((k) => caches.delete(k)))).then(() => self.clients.claim()));
});
self.addEventListener("fetch", (e) => {
  const req = e.request;
  if (req.method !== "GET" || new URL(req.url).origin !== self.location.origin) return;
  if (req.mode === "navigate") {
    e.respondWith(fetch(req).catch(() => caches.match("./", { cacheName: CACHE })));
    return;
  }
  e.respondWith(caches.match(req, { cacheName: CACHE, ignoreSearch: true }).then((r) => r || fetch(req)));
});
SW

echo "build/ ($PROFIL) :"
(cd "$OUT" && find . -type f -printf '%8s  %p\n' | sort -k2)
