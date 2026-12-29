#!/usr/bin/env python3
"""Génère la page Ports de kabel à partir de tools/docs/ports_data.py (composant commun ports_schema.py, v2) :
docs/images/ports-*-{fr,en}.svg, docs/ports.md, docs/ports.en.md, docs/ports.html, et pour l'interface Leptos
(vue « Ports », app/src/ui/ports.rs, même rendu que ports-view.js) :
  - app/src/ports_data.json : données FR/EN, SVG sans <style> (inclus par include_str!) ;
  - app/ports.css : feuille séparée du composant et des schémas. La CSP de kabel (style-src 'self') interdit les
    <style> en ligne : scripts/build-web.sh copie cette feuille (hachée) et app/index.html la charge.

Usage : python3 tools/docs/schema-ports.py
"""
import sys
from pathlib import Path

ICI = Path(__file__).resolve().parent
RACINE = ICI.parents[1]
sys.path.insert(0, str(ICI))
import ports_schema  # noqa: E402
from ports_data import DONNEES  # noqa: E402

if __name__ == '__main__':
    for p in ports_schema.generer(DONNEES, RACINE, ui_json=RACINE / 'app' / 'src' / 'ports_data.json',
                                  ui_css=RACINE / 'app' / 'ports.css'):
        print(p.relative_to(RACINE))
