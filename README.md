<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo/kabel-logo-sombre.svg">
    <img alt="kabel" src="docs/logo/kabel-logo-clair.svg" height="64">
  </picture>
</h1>

**by [Komavil](https://komavil.eu)** · [GitHub](https://github.com/komavil) · [YouTube](https://www.youtube.com/@komavil)

**Design and print labels for servers, switches and network cables** on a Niimbot D110. For Windows and Android. Alpha
version.

![Cable label with live preview](docs/screenshots/label-increment-en-dark.png)

## Download

[Latest release](https://github.com/komavil/kabel/releases/latest)

| System | File |
|---|---|
| Windows | `kabel-<version>-windows-x64-setup.exe` |
| Windows, portable | `kabel-<version>-windows-x64-portable.zip` |
| Android 8+ | `kabel-<version>-android.apk` |

Switch the printer on, do **not** pair it in the system settings, then press **Connect** in kabel.

## Features

- **Ready-made templates**: server, port, patch panel, cable flag (U11), power
- **Template editor**: text, QR code, barcode, icons
- **Series**: from a CSV file or a range such as `Gi1/0/1-48`
- **History** with reprint
- **Backup**, encrypted, by hand or scheduled
- **Updates** only if you agree
- **Theme**: light or dark
- **Languages**: English, French

No account, no server: your data stays on your device.

| | |
|---|---|
| ![Series of labels](docs/screenshots/batch-en-dark.png) | ![Template editor](docs/screenshots/editor-u11-en-dark.png) |

## Documentation

[Network ports](docs/ports.en.md) · [Build](docs/building.md) · [Code signing policy](CODE_SIGNING_POLICY.md) · [Changelog](CHANGELOG.md)

## License

[AGPL-3.0-or-later](LICENSE) — Gregory Roche and Claude Code. Printer protocol from [niimbluelib](https://github.com/MultiMote/niimbluelib) (MIT); Liberation Sans font (OFL 1.1).

> **Artificial intelligence is amazing — don't trust it.** Written with the help of an AI: check your backups 😊
