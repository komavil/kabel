<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo/kabel-logo-sombre.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/logo/kabel-logo-clair.svg">
    <img src="docs/logo/kabel-logo-clair.svg" alt="kabel" height="96">
  </picture>
</p>

# kabel — server and network cable labels for the Niimbot D110

> **Artificial intelligence is amazing — don't trust it.**
> kabel was written with the help of an AI: for all its talents, it sometimes gets things wrong, exactly like
> humans do. Check your backups 😊
>
> *L'intelligence artificielle est formidable, ne lui faites pas confiance.*
> *kabel a été écrit avec l'aide d'une IA : malgré tous ses talents, elle se trompe parfois, exactement comme les
> humains. Vérifiez vos sauvegardes 😊*

kabel is a small app for **Windows** and **Android** to design and print labels for servers, switch ports, patch
panels, PDUs and network cables (including **Niimbot U11 cable flags**) on a **Niimbot D110** label printer, with
templates. Interface in **English or French**. No account, no server, no data leaves your device.

**Current version: 0.0.1-alpha**, the first public alpha: expect rough edges and keep a backup of your templates.

kabel is written entirely in **Rust**: the business logic (`kabel-core`) and the interface (Leptos,
compiled to WebAssembly) are the same code in every form:

- **Installed app** (Tauri 2): Windows x64 installer, Windows portable zip, Android APK. Prints over **native
  Bluetooth**.
- **PWA** (web app) for Chrome / Edge on Windows and Chrome on Android, printing over **Web Bluetooth**. Self-host it
  with the `Dockerfile` (HTTPS is required in front for Web Bluetooth).

## Download

From the [releases](../../releases):

| File | Install |
|---|---|
| `kabel-<v>-windows-x64-setup.exe` | per-user install, no admin rights, Start menu entry. Needs WebView2 (present on Windows 10/11, downloaded if missing). |
| `kabel-<v>-windows-x64-portable.zip` | unzip anywhere and run `kabel\kabel.exe`; data stays in `kabel\kabel-data\` next to it |
| `kabel-<v>-android.apk` | Android 8.0+, arm64 / armv7. Allow installs from unknown sources, then grant "Nearby devices" on first "Connect" |
| `latest.json` | used by the built-in update (Windows): version, address and minisign signature of the installer |
| `SHA256SUMS` | `sha256sum -c SHA256SUMS --ignore-missing` or `Get-FileHash -Algorithm SHA256 <file>`; also checked by the built-in update |

The files are built from this repository with [`scripts/build-app.sh`](scripts/build-app.sh); the public
[GitHub Actions workflow](.github/workflows/ci.yml) tests and builds the same sources on every push — see the
[Code signing policy](#code-signing-policy).

Printer: switch the D110 on, Bluetooth on, **do not pair it** in the system settings; press **Connect** in kabel and
pick the D110 in the list.

### Updates (opt-in)

On first launch kabel asks: *"Check for updates automatically every 24 h? kabel will contact GitHub (github.com)
without sending any of your data."* Until you answer **Yes**, kabel makes **no automatic network request**; with
**No**, it only checks when you click **Check now**. The **Updates** page (*About* → *Open the Updates section*,
`#/maj`) shows the installed version, how kabel is installed, the latest release on GitHub with its date and
**release notes**, the last check, the automatic-check switch, **Check now** and **Download and install**. When a
newer version is found, a banner offers **View the update**.

The latest version is read from `api.github.com` (header `User-Agent: kabel/<version>`, nothing else is sent); files
come from `github.com` and GitHub's file host, port 443. Versions are compared with SemVer 2.0 rules (a pre-release
such as `0.0.1-alpha` is older than `0.0.2-alpha` and than `0.0.1`).

- **Windows (installed)**: the installer of the latest release is downloaded through `latest.json`; its minisign
  signature is checked against the public key in `tauri.conf.json` **and** its SHA-256 against `SHA256SUMS`
  of the same release (a mismatch or a missing entry refuses the install). It then runs silently (`/S`); kabel
  closes and the installer starts the new version. Data is kept.
- **Android**: the APK and `SHA256SUMS` of the release are downloaded into the app cache, the SHA-256 is
  compared, then the Android installer opens the APK (you confirm; the first time Android asks you to allow kabel to
  install apps). Same signing key, data kept.
- **Windows (portable)**: opens the release page; unpack the zip over the `kabel` folder and keep `kabel-data\`.
- **Web app**: the service worker fetches the new version from the server it was installed from (that server
  decides which version is served; no request to GitHub); **Reload** shows it.

## Uninstall

- **Windows (installer)**: *Settings → Apps → Installed apps → kabel → Uninstall* (or *Control Panel → Programs*).
  Your templates and history stay in `%LOCALAPPDATA%\io.github.gregoryrochevirt.kabel`; delete that folder to remove
  them too.
- **Windows (portable)**: delete the `kabel` folder (program and `kabel-data`).
- **Android**: long-press the kabel icon → *Uninstall* (or *Settings → Apps → kabel → Uninstall*); Android removes
  its data with it.
- **Web app**: uninstall it from the browser (*Apps* menu), then clear the site data of its address.

kabel changes nothing else on the system: no service, no driver, no startup entry, no system setting.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user
or the person installing or operating it. Templates, history and settings stay on the device (IndexedDB / app data).
The web app only talks to its own server (CSP `connect-src 'self'`) and works offline (service worker); the installed
app contacts GitHub only for update checks you asked for (see *Updates*). Application backups go only to the folder
you choose (see *Application backup*).

## Screenshots

Sample data only (generic names, documentation addresses). Light and dark themes, English and French interface.

| | |
|---|---|
| ![Label view: U11 cable flag with live preview, connected D110](docs/screenshots/label-u11-en-light.png) | ![Increment from the cursor: Gi1/0/12 to Gi1/0/24 in one click (French, dark theme)](docs/screenshots/label-increment-fr-dark.png) |
| **Label** — U11 cable flag, live preview, D110 connected | **Increment** — cursor on a number, Gi1/0/12 → Gi1/0/24 (French, dark) |
| ![Batch: CSV lines with an expanded range, one label per line](docs/screenshots/batch-fr-dark.png) | ![Template editor: U11 cable flag, editable preview and element properties](docs/screenshots/editor-u11-fr-dark.png) |
| **Batch** — CSV lines, `srv-1-4` range expanded (French, dark) | **Template editor** — U11 flag, editable preview, properties (French, dark) |
| ![Printer panel: status, battery and print density](docs/screenshots/printer-en-light.png) | ![Local print history with reprint and open in batch](docs/screenshots/history-en-light.png) |
| **Printer** — status, battery, density | **History** — local only, reprint or reopen in batch |
| ![Ports and network flows page](docs/screenshots/ports-fr-dark.png) | ![About page: version, licence, updates, language and theme](docs/screenshots/about-en-light.png) |
| **Ports and network flows** (French, dark) | **About** — version, AGPL licence, opt-in updates, language, theme |

## Features

| View | What you do there |
|---|---|
| **Label** | pick a template, fill the fields, live preview (exact 1-bit bitmap, zoom ×1 to ×4), copies, **Print**, "Add to batch", **PNG** export (the exact bitmap sent to the printer) |
| **Batch** | CSV (file or paste) → one label per line; ranges; numbering; thumbnail of every label; **Print the batch** |
| **Templates** | built-in and personal templates; editor; JSON import / export |
| **History** | last 500 prints; **Reprint** in one tap (frozen copy of the template); "Open" / "Open in batch" |
| **About** | version, license, privacy, AI notice, update summary, **language** (English / Français), theme, ports, **application backup** |
| **Updates** (from About) | installed and latest version, release notes, automatic check (opt-in), **Check now**, **Download and install** (SHA-256 checked) |

Top bar: **Connect** (installed app: list of nearby Niimbot printers, last used first, signal strength), printer
model, battery, print progress. Printer window: model, battery, serial, **density** (D110: 1-3, default 2), forced
print task.

### Rendering

- 203 dpi (8 dots/mm), pure black and white: what you see is what is printed. Text uses the embedded Liberation Sans
  font, so the output is identical on every device.
- D110 print head = 96 dots = 12 mm across the roll. Wider labels: only the central 12 mm band is printed; the preview
  shades the unprinted edges in red.

### Label sizes (roll width × length)

12×40, 12×30, 12×22, 15×30, 14×50, **U11 cable flag 12.5×109**, legacy cable flag 12.5×109 (flag A | wrap | flag B,
kept for 1.x templates) and **custom** (width 5-50 mm, length 10-300 mm).

### U11 cable flags

Niimbot U11 (and U12-U15, same shape) labels are 12.5 × 109 mm: **face 1 (37 mm) | face 2 (37 mm) | tail
35 × 7 mm**. The tail wraps around the cable and is **never printed**; the two faces stick back to back.

- Folding is a half turn around an axis parallel to the cable: each face reads **as printed, upright** from its own
  side (no mirrored glyphs, top stays on top); only the cable side changes (right of face 2, left of face 1).
- The built-in template puts **one cable end per face**, in large type: face 1 = **this end**, face 2 = **the other
  end**. Each face: device in bold on the top line, port on the bottom line, and an arrow on the cable side (up on
  face 1, down on face 2). Both faces use the same boxes and alignment groups, so sizes and lines match.
  Layout per 37 mm face: face 1 arrow x 1-4 mm, text x 5-36 mm; face 2 text x 1-32 mm, arrow x 33-36 mm; device line
  y 0.6-6.8 mm, port line y 6.8-11.9 mm; 1 mm clear at each end of a face (fold, edge), nothing outside the 12 mm
  print head band.
- Element **Face** property (flags): *Both faces* (default), *Face 1 only* or *Face 2 only* (JSON `zone`: `face`,
  `face1`, `face2`; never mirrored).
- With *Face 2 mirrored* on, face 1 receives the left/right mirror of the layout (positions, alignment and left/right
  arrows swapped); up/down arrows keep their direction, since the fold keeps the top on top.
- Option **Tail first**: when the printer feeds the tail out first, the bitmap is rotated 180° before printing; the
  preview shows the tail on the left and the output order (*tail, face 1, face 2*).
- The editor keeps elements on the faces (anything dropped on the tail moves back onto the face).

### Built-in templates

| Template | Size | Fields |
|---|---|---|
| Server | 12×40 | hostname, mgmt IP, iDRAC/iLO, serial number, QR |
| Port / patch | 12×30 | switch / panel, port (switch icon) |
| Cable flag | U11 12.5×109 | face 1: this end (device + port, up arrow), face 2: other end (device + port, down arrow) |
| Short cable | 12×22 | text, colour, VLAN (white on black) |
| PDU / power | 15×30 | PDU, outlet, feed A/B (lightning icon) |
| Server + barcode | 14×50 | hostname, IP, QR, serial number as Code128 |

Built-in templates are read-only: "Copy and edit" makes a personal one.

### Template editor

- Elements: **text** (auto-fit to its box, bold, alignment, white on black, line breaks, **alignment group**: texts
  of the same group get the same font size, the smallest that fits), **QR code**, **Code128 barcode**, **line**,
  **box** (rounded corners), **icon** (server, switch, RJ45, power, outlet, warning, network, rack), **arrow**
  (left, right, up, down).
- Variable fields: write `{{name}}` in a text, QR or barcode; the field list (label, preview example) updates itself.
- Placement in mm, or **drag** on the preview (0.1 mm steps), arrow keys (0.25 mm, Shift = 1 mm), Delete. Draw
  order, duplicate, delete. Unsaved changes are flagged and confirmed on close.
- **JSON** export (one template or all personal ones) and import, schema `kabel/1` (1.x files are accepted).

### Increment from the label text

In the Label view, put the cursor (or tap the preview) on a **run of digits** (the `12` of `Gi1/0/12`) or a **single
letter** (the `a` of `esx-01a`): an **Increment** panel asks "up to", shows the count and values, then **Print**
or **View in Batch**. Leading zeros are kept, up or down; letters `a`→`z`, `A`→`Z`. Max 1000 labels per series.

### Batch

- **CSV** or pasted lines: separator detected (`;` `,` tab), quotes handled. With "1st line = field names", columns
  map to the template `{{fields}}`; otherwise in field order. Missing fields take the values typed in the Label view.
- **Ranges** (option): `Gi1/0/1-48` → 48 labels, `01-24`, `esx-01a-d`.
- **Numbering**: field, start, count and pattern (`cable-{n:3}` → `cable-001`…).

```
switch;port
sw-core-01;Gi1/0/1-48
sw-core-02;Te1/1/1-4
```

## Application backup

*About → Application backup* (`#/sauvegarde`). The **backup file** (`.kbak`) holds **the whole kabel state**:
personal templates, print history, settings and entered values, local preferences (language, theme, update
choice, last printer), the current batch and, in the installed app, the scheduled backup settings. It is **not**
the template export (*Templates → Export*, a `kabel/1` JSON configuration file you can share): the backup puts kabel
back exactly as it was.

- File name `kabel-<host>-<YYYYMMDD-HHMMSS>-v<version>.kbak`; format `.kbak` v1: `KBAK1\n` magic, one readable JSON
  header line (app, version, date, host, SHA-256), then a **tar + zstd** archive encrypted with **AES-256-GCM**
  (key = scrypt N=2^15, r=8, p=1 from your passphrase; the header is authenticated). Inside: `manifest.json` with
  the SHA-256 of every item, then `data/…`. Without the passphrase the file cannot be read: keep it somewhere else.
- **Installed app (Windows)**: destination folder — local folder, mounted share, Windows UNC path of an SMB
  share (`\\nas\backups\kabel`) or mounted NFS export; **Test destination** (write, read back, delete); backup at
  every start and/or every 24 h while kabel runs; retention (14 files of this computer by default, other files are
  never touched); **Back up now**; last success / last failure shown. The passphrase for scheduled backups is kept
  encrypted on the computer (Windows: DPAPI of the user account; elsewhere: random local key in a private file) and
  never shown again. Default folder: `Documents\kabel-backups` (portable version: `kabel-backups` next to `kabel.exe`).
- **Android**: same screen, but the destination is the app folder on the device
  (`Android/data/io.github.gregoryrochevirt.kabel/files/Documents/kabel-backups`, copy it over USB; erased when the
  app is uninstalled) — network shares are not supported. Restoring from any `.kbak` file picked on the device works.
- **Web app**: manual only — the backup is downloaded, and restored from a picked file. A browser cannot write to a
  folder in the background, so there is no scheduled backup: copy the downloaded file to your NAS, or use the
  installed app.
- **Restore**: pick a backup (destination list or file) and type its passphrase → checks (same app, version ≤
  installed, decryption, archive and per-item SHA-256) → preview (templates, prints, settings, batch…) → the current
  state is **backed up first** (installed app: into the destination; web app: downloaded, same passphrase) → data
  replaced, interface reloaded.
- **Interoperability**: the `.kbak` v1 format is shared with the other applications of the same author;
  `core/tests/kbak_interop.rs` checks it both ways against the Python reference implementation
  (`KBAK_REF=/path/to/appbackup.py cargo test -p kabel-core --test kbak_interop`; `tools/kbak_interop.py` opens or
  writes a file with that reference).

## Ports

kabel has no application server and the installed app listens on no port. Diagrams and the full table:
[docs/ports.en.md](docs/ports.en.md) (French: [docs/ports.md](docs/ports.md), standalone page with light / dark
theme: [docs/ports.html](docs/ports.html)); also in the app, *About* → *Ports and network flows*.

| Source → Destination | Port | Protocol |
|---|---|---|
| Browser (Chrome, Edge) → TLS reverse proxy | 443 | TCP |
| TLS reverse proxy → kabel container (nginx) | 8080 | TCP |
| Device (browser or kabel app) → Niimbot D110 | — | Bluetooth LE |
| Browser (service worker) → PWA origin server *(optional, on consent)* | 443 | TCP |
| Installed Windows app → github.com, *.githubusercontent.com *(optional, on consent)* | 443 | TCP |
| Portable / Android app → api.github.com *(optional, on consent)* | 443 | TCP |
| Windows installer → Microsoft (WebView2) *(only if missing)* | 443 | TCP |
| Image build machine → github.com *(at build time)* | 443 | TCP |
| Installed app computer (system SMB client) → NAS *(application backup, if the destination is an SMB share)* | 445 | TCP |
| Installed app computer (system NFS client) → NAS *(application backup, if the destination is an NFS export)* | 2049 | TCP |

![PWA behind a TLS reverse proxy](docs/images/ports-pwa-proxy-en.svg)

![Installed app](docs/images/ports-appli-en.svg)

Names and logos shown in the diagrams are trademarks of their respective owners; logos from
[Simple Icons](https://simpleicons.org) (CC0).

## Code signing policy

Windows binaries (`kabel.exe` and the `kabel-<v>-windows-x64-setup.exe` installer) are built from the sources of
this repository only. Once the application below is accepted, they will be built by a public GitHub Actions workflow on
GitHub-hosted runners, from a release tag, and signed only after manual approval.

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org) *(application in progress: until it is accepted, Windows binaries are
not Authenticode-signed)*.

- Committers and reviewers: [Gregory Roche](https://github.com/gregoryrochevirt) (single maintainer; every external
  contribution is reviewed before merge)
- Approvers: [Gregory Roche](https://github.com/gregoryrochevirt)
- Privacy policy: see [Privacy](#privacy) — this program will not transfer any information to other networked
  systems unless specifically requested by the user or the person installing or operating it.

Only binaries built from this project's own source code are signed. The Android APK is signed with the author's own
key (not by SignPath). Updates for the installed Windows app are additionally verified with a minisign signature
(public key in `src-tauri/tauri.conf.json`) and, like the Android APK, against the release `SHA256SUMS` file.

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

## Known limits

- Printing on a real D110 depends on its firmware: the protocol is checked byte for byte against niimbluelib and
  against a simulated printer, not on hardware by the authors. Only the D110 print task is implemented.
- Which end of a U11 label leaves the printer first may depend on the roll: use the *Tail first* option.
- The PWA manifest is in French (static file).

## Credits and license

Authors: **Gregory Roche and Claude Code**. Source code: <https://github.com/komavil/kabel>.

kabel is released under the **GNU Affero General Public License v3.0 or later** (`AGPL-3.0-or-later`) — see
[`LICENSE`](LICENSE) ([full text](https://www.gnu.org/licenses/agpl-3.0.html)). The embedded Liberation Sans font stays under the SIL Open Font License 1.1
(`core/assets/fonts/OFL.txt`).
Niimbot protocol: port of [niimbluelib](https://github.com/MultiMote/niimbluelib) (MIT, NiimBlue project by
MultiMote). QR mask choice from qrcode-generator (MIT), Code128 from JsBarcode (MIT). Bluetooth in the installed app:
tauri-plugin-blec. Interface: Leptos. All Rust dependencies are under licenses compatible with the AGPL (MIT,
Apache-2.0, BSD, Zlib, ISC, Unicode, MPL-2.0, CC0, CDLA-Permissive-2.0).
