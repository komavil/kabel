#!/usr/bin/env bash
# kabel 2.0 — développement : construit l'interface en mode debug puis la sert sur http://localhost:5173
# (devUrl de src-tauri/tauri.conf.json, lancé par « npx tauri dev » ; seul, pour la PWA dans Chrome / Edge).
# Pas de rechargement à chaud : relancer après une modification (compilation incrémentale, quelques secondes).
set -euo pipefail
cd "$(dirname "$0")/.."
bash scripts/build-web.sh --debug
exec python3 -m http.server 5173 --bind 127.0.0.1 --directory build
