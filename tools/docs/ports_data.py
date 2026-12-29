"""Flux réseau de kabel (source unique de la page Ports : doc, schémas, vue Ports de l'interface Leptos).

Relevé dans le code (2026-12-25, revérifié le 2026-12-26) :
- nginx.conf : écoute 8080 (HTTP), CSP connect-src 'self' (la PWA ne parle qu'à son serveur), Permissions-Policy
  bluetooth=(self) ; Dockerfile / Dockerfile.release : nginx-unprivileged, EXPOSE 8080 ;
- app/src/ble.rs : Web Bluetooth (PWA) ou tauri-plugin-blec (appli installée), service GATT Niimbot ;
- app/src/update.rs, src-tauri/src/maj.rs (section Mise à jour, 2026-12-27) : PWA = service worker (même origine) ;
  appli installée = api.github.com (dernière version, notes) ; « Télécharger et installer » : Windows installé =
  updater Tauri (latest.json + installateur sur github.com / *.githubusercontent.com) + SHA256SUMS, Android =
  APK + SHA256SUMS (github.com / *.githubusercontent.com, MajPlugin.kt) ; aucune requête automatique sans
  accord (kabel.maj.auto) ;
- src-tauri/tauri.conf.json : CSP connect-src 'self' ipc: http://ipc.localhost https://api.github.com, endpoint
  updater github.com, webviewInstallMode downloadBootstrapper ;
- scripts/dev-web.sh : serveur de développement 127.0.0.1:5173 ;
- src-tauri/src/backup.rs (2.2.0) : sauvegarde de l'application écrite dans un dossier (local, partage SMB monté ou
  chemin UNC, NFS monté) : les flux SMB 445/TCP et NFS 2049/TCP sont ceux du client du système vers le NAS.
Adresses : exemples RFC 5737 uniquement.
"""

# Icône de kabel (tracé 24×24 au trait) : étiquette à pointe avec un K, d'après le logo de l'interface.
ICONE_KABEL = 'M3 6.5h13l5 5.5-5 5.5H3z M7 9.5v5 M10.5 9.5L7.6 12l3 2.5'

DONNEES = {
    'id': 'kabel',
    'name': 'kabel',
    'icon_app': ICONE_KABEL,
    'intro': {
        'fr': "Aucun serveur applicatif : la PWA est un site statique servi en HTTPS (le Web Bluetooth l'exige). "
              "L'impression passe en Bluetooth LE vers la D110. L'appli installée n'écoute sur aucun port.",
        'en': 'No application server: the PWA is a static site served over HTTPS (Web Bluetooth requires it). '
              'Printing goes over Bluetooth LE to the D110. The installed app listens on no port.',
    },
    'flows': [
        {'id': 'pwa-https', 'src': {'fr': 'Navigateur (Chrome, Edge)', 'en': 'Browser (Chrome, Edge)'},
         'dst': {'fr': 'Reverse proxy TLS', 'en': 'TLS reverse proxy'}, 'port': '443', 'proto': 'TCP', 'required': True},
        {'id': 'pwa-http', 'src': {'fr': 'Reverse proxy TLS', 'en': 'TLS reverse proxy'},
         'dst': {'fr': 'Conteneur kabel (nginx)', 'en': 'kabel container (nginx)'}, 'port': '8080', 'proto': 'TCP',
         'required': True},
        {'id': 'ble', 'src': {'fr': 'Appareil (navigateur ou appli kabel)', 'en': 'Device (browser or kabel app)'},
         'dst': 'Niimbot D110', 'port': '—', 'proto': 'Bluetooth LE', 'required': True,
         'note': {'fr': 'pour imprimer, sans appairage', 'en': 'to print, no pairing'}},
        {'id': 'maj-sw', 'src': {'fr': 'Navigateur (service worker)', 'en': 'Browser (service worker)'},
         'dst': {'fr': "Serveur d'origine de la PWA", 'en': 'PWA origin server'}, 'port': '443', 'proto': 'TCP',
         'required': False, 'note': {'fr': 'mise à jour de la PWA, sur accord', 'en': 'PWA update, on consent'}},
        {'id': 'maj-updater', 'src': {'fr': 'Appli installée (Windows, Android)', 'en': 'Installed app (Windows, Android)'},
         'dst': 'github.com, *.githubusercontent.com', 'port': '443', 'proto': 'TCP', 'required': False,
         'note': {'fr': 'téléchargement vérifié (SHA256SUMS), au clic', 'en': 'checked download (SHA256SUMS), on click'}},
        {'id': 'maj-api', 'src': {'fr': 'Appli installée (Windows, portable, Android)', 'en': 'Installed app (Windows, portable, Android)'},
         'dst': 'api.github.com', 'port': '443', 'proto': 'TCP', 'required': False,
         'note': {'fr': 'dernière version publiée, sur accord ou au clic', 'en': 'latest release, on consent or on click'}},
        {'id': 'webview2', 'src': {'fr': 'Installateur Windows', 'en': 'Windows installer'}, 'dst': 'Microsoft (WebView2)',
         'port': '443', 'proto': 'TCP', 'required': False,
         'note': {'fr': 'seulement si WebView2 est absent', 'en': 'only if WebView2 is missing'}},
        {'id': 'release', 'src': {'fr': "Poste de construction de l'image", 'en': 'Image build machine'},
         'dst': 'github.com', 'port': '443', 'proto': 'TCP', 'required': True,
         'note': {'fr': "à la construction (Dockerfile.release)", 'en': 'at build time (Dockerfile.release)'}},
        {'id': 'dev', 'src': {'fr': 'Navigateur du développeur', 'en': 'Developer browser'},
         'dst': 'scripts/dev-web.sh (127.0.0.1)', 'port': '5173', 'proto': 'TCP', 'required': False,
         'note': {'fr': 'développement seulement', 'en': 'development only'}, 'hors_schema': True},
        {'id': 'bak-smb', 'src': {'fr': "Poste de l'appli installée (client SMB)", 'en': 'Installed app computer (SMB client)'},
         'dst': {'fr': 'NAS / serveur de fichiers', 'en': 'NAS / file server'}, 'port': '445', 'proto': 'TCP', 'required': False,
         'note': {'fr': "sauvegarde de l'application vers un partage SMB", 'en': 'application backup to an SMB share'}},
        {'id': 'bak-nfs', 'src': {'fr': "Poste de l'appli installée (client NFS)", 'en': 'Installed app computer (NFS client)'},
         'dst': {'fr': 'NAS / serveur de fichiers', 'en': 'NAS / file server'}, 'port': '2049', 'proto': 'TCP', 'required': False,
         'note': {'fr': "sauvegarde de l'application vers un export NFS monté", 'en': 'application backup to a mounted NFS export'}},
    ],
    'notes': [
        {'fr': "La PWA ne fait aucune autre requête (CSP connect-src 'self').",
         'en': "The PWA makes no other request (CSP connect-src 'self')."},
        {'fr': 'Ne pas appairer la D110 dans les réglages du système : kabel s’y connecte directement.',
         'en': 'Do not pair the D110 in the system settings: kabel connects to it directly.'},
        {'fr': "Sauvegarde de l'application : kabel écrit dans un dossier ; sur un NAS, c'est le client SMB ou NFS du "
               "système qui parle au serveur. La PWA n'a qu'un export / import manuel, sans flux réseau.",
         'en': 'Application backup: kabel writes to a folder; on a NAS, the system SMB or NFS client talks to the '
               'server. The PWA only has manual export / import, with no network flow.'},
    ],
    'deployments': [
        {'id': 'pwa-proxy', 'title': {'fr': 'PWA derrière un reverse proxy TLS', 'en': 'PWA behind a TLS reverse proxy'},
         'nodes': [
             {'id': 'd110', 'col': 0, 'row': 0, 'rows': 2, 'icon': 'imprimante', 'label': 'Niimbot D110',
              'sub': [{'fr': 'pas d’IP', 'en': 'no IP'}]},
             {'id': 'nav', 'col': 1, 'row': 0, 'rows': 2, 'icon': 'googlechrome',
              'label': {'fr': 'Navigateur', 'en': 'Browser'}, 'sub': ['Chrome / Edge']},
             {'id': 'proxy', 'col': 2, 'row': 0, 'rows': 2, 'icon': 'traefikproxy',
              'label': {'fr': 'Reverse proxy TLS', 'en': 'TLS reverse proxy'}, 'sub': ['203.0.113.10']},
             {'id': 'kabel', 'col': 3, 'row': 0, 'rows': 2, 'icon': 'self',
              'label': {'fr': 'Conteneur kabel', 'en': 'kabel container'}, 'sub': ['nginx', '198.51.100.20']},
         ],
         'zones': [{'label': {'fr': 'Hôte Docker', 'en': 'Docker host'}, 'nodes': ['kabel']}],
         'links': [
             {'from': 'nav', 'to': 'd110', 'proto': 'autre', 'autre': 'Bluetooth LE', 'flow': 'ble'},
             {'from': 'nav', 'to': 'proxy', 'port': '443', 'proto': 'tcp', 'flow': 'pwa-https'},
             {'from': 'nav', 'to': 'proxy', 'port': '443', 'proto': 'tcp', 'flow': 'maj-sw'},
             {'from': 'proxy', 'to': 'kabel', 'port': '8080', 'proto': 'tcp', 'flow': 'pwa-http'},
         ]},
        {'id': 'appli', 'title': {'fr': 'Appli installée (Windows, Android)', 'en': 'Installed app (Windows, Android)'},
         'desc': {'fr': 'GitHub seulement pour les mises à jour acceptées ; NAS seulement si la sauvegarde y est dirigée.',
                  'en': 'GitHub only for accepted updates; NAS only if backups are sent there.'},
         'nodes': [
             {'id': 'd110', 'col': 0, 'row': 0, 'rows': 2, 'icon': 'imprimante', 'label': 'Niimbot D110'},
             {'id': 'app', 'col': 1, 'row': 0, 'rows': 4, 'icon': 'self', 'label': {'fr': 'Appli kabel', 'en': 'kabel app'},
              'sub': ['Windows x64 / Android 8+', {'fr': 'aucun port en écoute', 'en': 'no listening port'}]},
             {'id': 'gh', 'col': 2, 'row': 0, 'rows': 2, 'icon': 'github', 'label': 'GitHub',
              'sub': ['github.com', 'api.github.com']},
             {'id': 'ms', 'col': 2, 'row': 2, 'rows': 2, 'icon': 'internet', 'label': 'Microsoft',
              'sub': [{'fr': 'WebView2 (si absent)', 'en': 'WebView2 (if missing)'}]},
             {'id': 'nas', 'col': 0, 'row': 2, 'rows': 2, 'icon': 'stockage', 'label': {'fr': 'NAS (sauvegardes)', 'en': 'NAS (backups)'},
              'sub': ['SMB / NFS', '192.0.2.50']},
         ],
         'links': [
             {'from': 'app', 'to': 'd110', 'proto': 'autre', 'autre': 'Bluetooth LE', 'flow': 'ble'},
             {'from': 'app', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'flow': 'maj-updater'},
             {'from': 'app', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'flow': 'maj-api'},
             {'from': 'app', 'to': 'ms', 'port': '443', 'proto': 'tcp', 'flow': 'webview2'},
             {'from': 'app', 'to': 'nas', 'port': '445', 'proto': 'tcp', 'flow': 'bak-smb'},
             {'from': 'app', 'to': 'nas', 'port': '2049', 'proto': 'tcp', 'flow': 'bak-nfs'},
         ]},
        {'id': 'image', 'title': {'fr': "Construction de l'image", 'en': 'Building the image'},
         'desc': {'fr': "Dockerfile.release : l'interface est téléchargée une fois, à la construction.",
                  'en': 'Dockerfile.release: the UI is downloaded once, at build time.'},
         'nodes': [
             {'id': 'build', 'col': 0, 'row': 0, 'rows': 2, 'icon': 'docker',
              'label': {'fr': 'Poste de construction', 'en': 'Build machine'}, 'sub': ['docker build']},
             {'id': 'gh', 'col': 1, 'row': 0, 'rows': 2, 'icon': 'github', 'label': 'GitHub',
              'sub': [{'fr': 'releases kabel', 'en': 'kabel releases'}]},
         ],
         'links': [
             {'from': 'build', 'to': 'gh', 'port': '443', 'proto': 'tcp', 'flow': 'release'},
         ]},
    ],
}
