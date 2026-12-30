# Code signing policy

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

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user
or the person installing or operating it. Templates, history and settings stay on the device (IndexedDB / app data).
The web app only talks to its own server (CSP `connect-src 'self'`) and works offline (service worker); the installed
app contacts GitHub only for update checks you asked for. Application backups go only to the folder
you choose.
