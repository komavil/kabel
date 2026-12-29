# kabel — Ports et flux réseau

Aucun serveur applicatif : la PWA est un site statique servi en HTTPS (le Web Bluetooth l'exige). L'impression passe en Bluetooth LE vers la D110. L'appli installée n'écoute sur aucun port.

### PWA derrière un reverse proxy TLS

![PWA derrière un reverse proxy TLS](images/ports-pwa-proxy-fr.svg)

### Appli installée (Windows, Android)

GitHub seulement pour les mises à jour acceptées ; NAS seulement si la sauvegarde y est dirigée.

![Appli installée (Windows, Android)](images/ports-appli-fr.svg)

### Construction de l'image

Dockerfile.release : l'interface est téléchargée une fois, à la construction.

![Construction de l'image](images/ports-image-fr.svg)

_TCP ━━ · UDP ╍╍ · Autre (série, Bluetooth, local…) ┈┈ — la flèche part de qui ouvre la connexion ; pastille en tirets : optionnel._

## Flux

| Source → Destination | Port | Protocole |
|---|---|---|
| Navigateur (Chrome, Edge) → Reverse proxy TLS | 443 | TCP |
| Reverse proxy TLS → Conteneur kabel (nginx) | 8080 | TCP |
| Appareil (navigateur ou appli kabel) → Niimbot D110 — pour imprimer, sans appairage | — | Bluetooth LE |
| Navigateur (service worker) → Serveur d'origine de la PWA _(optionnel)_ — mise à jour de la PWA, sur accord | 443 | TCP |
| Appli installée (Windows, Android) → github.com, *.githubusercontent.com _(optionnel)_ — téléchargement vérifié (SHA256SUMS), au clic | 443 | TCP |
| Appli installée (Windows, portable, Android) → api.github.com _(optionnel)_ — dernière version publiée, sur accord ou au clic | 443 | TCP |
| Installateur Windows → Microsoft (WebView2) _(optionnel)_ — seulement si WebView2 est absent | 443 | TCP |
| Poste de construction de l'image → github.com — à la construction (Dockerfile.release) | 443 | TCP |
| Navigateur du développeur → scripts/dev-web.sh (127.0.0.1) _(optionnel)_ — développement seulement | 5173 | TCP |
| Poste de l'appli installée (client SMB) → NAS / serveur de fichiers _(optionnel)_ — sauvegarde de l'application vers un partage SMB | 445 | TCP |
| Poste de l'appli installée (client NFS) → NAS / serveur de fichiers _(optionnel)_ — sauvegarde de l'application vers un export NFS monté | 2049 | TCP |

**À savoir**

- La PWA ne fait aucune autre requête (CSP connect-src 'self').
- Ne pas appairer la D110 dans les réglages du système : kabel s’y connecte directement.
- Sauvegarde de l'application : kabel écrit dans un dossier ; sur un NAS, c'est le client SMB ou NFS du système qui parle au serveur. La PWA n'a qu'un export / import manuel, sans flux réseau.

_Logos : Simple Icons (CC0). Les noms et logos cités sont des marques de leurs propriétaires respectifs, utilisés pour désigner les produits._

_Généré par tools/docs/schema-ports.py à partir de tools/docs/ports_data.py._
