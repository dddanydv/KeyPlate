# KeyPlate — Signing, Auto-Updates & Open Distribution

## 1. Cryptographic Verification & Release Artifacts
Every GitHub Release (`v*`) publishes:
- **Desktop signed updates (`minisign`):** `latest.json` + `.sig` files verified against the public key embedded in `apps/keyplate-ui/src-tauri/tauri.conf.json`.
- **Spooler & Web UI (`SHA256SUMS.txt`):** `keyplate-spooler` verifies SHA-256 digests before atomic binary replacement and synchronized `keyplate-ui-dist.tar.gz` update.
- **Android signed release APK:** aligned with `zipalign -p -f 4`, signed with the permanent release keystore (`apksigner verify --print-certs`), and size-gated in CI (`< 50 MB`).

## 2. Android Open Distribution (Obtainium / IzzyOnDroid / F-Droid)
- **Obtainium:** import `packaging/android/obtainium-config.json` to track signed GitHub Releases automatically.
- **IzzyOnDroid / Self-hosted F-Droid repo:** directly compatible with our permanently signed `Keyplate-android-arm64.apk`.
- **F-Droid Main (planned v2.0):** official F-Droid Main requires compiling every native `.so` from source; replacing the prebuilt `libpdfium.so` binary download with a source-built / Android `PdfRenderer` backend is tracked in `ROADMAP.md` (`v2.0.0`).

## 3. Linux Flatpak (Flathub-ready)
Manifest and AppStream metadata live in `packaging/flatpak/`:
- `dev.keyplate.studio.yml` (includes `--share=network` for LAN/SNMP/IPP/mDNS and `org.freedesktop.Notifications`)
- `dev.keyplate.studio.metainfo.xml`
- `dev.keyplate.studio.desktop`

For Flathub submission, generate offline Cargo/npm source manifests (`flatpak-cargo-generator` and `flatpak-node-generator`) and bundle a source-built PDFium module.

## 4. Windows Code Signing (SignPath Foundation)
To eliminate Windows SmartScreen warnings for free open-source releases:
1. Apply at https://signpath.org/ (Open Source plan — requires OSI license GPL-3.0-or-later, public CI builds, and clear security policy: `LICENSE` and `SECURITY.md` are already in place).
2. Once approved, add `SIGNPATH_API_TOKEN`, `SIGNPATH_ORG_ID`, and `SIGNPATH_PROJECT_SLUG` to GitHub Secrets and add `signpath/github-action-submit-signing-request` to `.github/workflows/release.yml` for the Windows NSIS/MSI artifacts.