#!/usr/bin/env python3
"""Captures de la vue Ports de l'interface réelle (build/, servi avec la CSP de nginx.conf) :
<sortie>/<prefixe>-ui-{fr,en}-{clair,sombre}[-<onglet>].png, 1440 px, Chromium sans écran (Playwright).
Échoue si la page lève une erreur JavaScript ou une violation de CSP.
Usage : <python avec playwright> tools/docs/ports-ui-captures.py <sortie> <prefixe>   (après scripts/build-web.sh)"""
import mimetypes
import os
import re
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

RACINE = Path(__file__).resolve().parents[2]
BUILD = RACINE / 'build'
out, pre = Path(sys.argv[1]), sys.argv[2]
out.mkdir(parents=True, exist_ok=True)
CSP = re.search(r'location = /index\.html \{[^\n]*Content-Security-Policy "([^"]+)"',
                (RACINE / 'nginx.conf').read_text()).group(1)
mimetypes.add_type('application/wasm', '.wasm')
mimetypes.add_type('text/javascript', '.js')


def servir(route):
    p = route.request.url.split('://', 1)[1].split('/', 1)[1].split('?')[0].split('#')[0] or 'index.html'
    f = BUILD / p
    if not f.is_file():
        return route.fulfill(status=404, body='')
    h = {'content-type': mimetypes.guess_type(f.name)[0] or 'application/octet-stream'}
    if f.suffix == '.html':
        h['content-security-policy'] = CSP
    route.fulfill(status=200, headers=h, body=f.read_bytes())


erreurs = []
with sync_playwright() as p:
    b = p.chromium.launch(executable_path=os.environ.get('PLAYWRIGHT_CHROMIUM') or None)
    for lang in ('fr', 'en'):
        for th in ('clair', 'sombre'):
            ctx = b.new_context(viewport={'width': 1440, 'height': 900}, service_workers='block')
            ctx.add_init_script(f"localStorage.setItem('kabel.langue','{lang}');localStorage.setItem('kabel.theme','{th}');"
                                "localStorage.setItem('kabel.maj.auto','0');")
            ctx.route('http://kabel.test/**', servir)
            pg = ctx.new_page()
            pg.on('pageerror', lambda e: erreurs.append(str(e)))
            pg.on('console', lambda m: erreurs.append(m.text) if m.type == 'error' else None)
            pg.goto('http://kabel.test/index.html#/ports')
            pg.wait_for_selector('#h-ports', state='visible')
            onglets = pg.locator('.psv-tab')
            n = onglets.count() or 1
            for i in range(n):
                if onglets.count():
                    onglets.nth(i).click()
                f = out / (f'{pre}-ui-{lang}-{th}' + (f'-{i + 1}' if n > 1 else '') + '.png')
                pg.screenshot(path=str(f), full_page=True)
                print(f)
            ctx.close()
    b.close()
if erreurs:
    print('ERREURS :', erreurs)
    sys.exit(1)
