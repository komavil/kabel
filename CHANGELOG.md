# Changelog

All notable changes to kabel. Versions follow [SemVer](https://semver.org/).

## 0.0.2-alpha — 2026-12-29

### Fixed
- **Application backup**: `.kbak` files made by earlier versions of kabel, whose version numbers were higher, were refused
  as "newer than the installed version". They can be restored again. Backups now carry a `generation` field, so that
  version numbers are only compared within the same numbering.

## 0.0.1-alpha — 2026-12-29

First public alpha version (Windows and Android). Expect rough edges, and keep a backup of your templates.

- **Labels** for servers, switch ports, patch panels, PDUs and network cables on a **Niimbot D110**: built-in and
  personal templates, editor, live 1-bit preview, U11 cable flags, QR codes and Code128, PNG export.
- **Batches**: CSV file or paste, ranges (`Gi1/0/1-48`), numbering, increment at the cursor, print all.
- **Bluetooth printing** without pairing: printer list, battery, density, print progress; local history with reprint.
- **Application backup**: whole state in an encrypted `.kbak` file, restore with preview; scheduled backup to a local
  folder or a network share (Windows).
- **Updates** on consent only: release notes, download and install; the Windows installer is checked by signature and
  SHA-256, the Android package by SHA-256.
- English and French, light and dark themes. No account, no server, no data sent.

Known limits: Windows binaries are not Authenticode-signed yet (SmartScreen may warn); printing depends on the
firmware of the printer; only the D110 is supported.
