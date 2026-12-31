<p align="center">
  <img src="apps/keyplate-ui/src-tauri/icons/128x128@2x.png" alt="Keyplate Logo" width="100" height="100">
</p>

<h1 align="center">Keyplate</h1>

<p align="center">
  <strong>Open-source Prepress Studio, ICC/CMYK Soft-Proofing, PPD Control & Network Print Server.</strong>
</p>

<p align="center">
  <strong>English</strong> · <a href="README.it.md">Italiano</a> · <a href="ROADMAP.md">Roadmap</a> · <a href="https://github.com/dddanydv/KeyPlate/discussions">Discussions</a> · <a href="https://discord.gg/YOUR_INVITE_CODE">Discord</a>
</p>

<p align="center">
  <img src="https://img.shields.io/github/actions/workflow/status/dddanydv/KeyPlate/ci.yml?branch=main&label=CI&style=flat-square" alt="CI Status">
  <img src="https://img.shields.io/github/v/release/dddanydv/KeyPlate?label=Latest%20Release&style=flat-square&color=success" alt="Latest Release">
  <img src="https://img.shields.io/github/license/dddanydv/KeyPlate?style=flat-square&color=blue" alt="License">
  <img src="https://img.shields.io/badge/Rust-2024-orange?style=flat-square" alt="Rust">
  <img src="https://img.shields.io/badge/Tauri-v2-blueviolet?style=flat-square" alt="Tauri">
  <img src="https://img.shields.io/badge/Svelte-v5-ff3e00?style=flat-square" alt="Svelte 5">
</p>

---

Keyplate is a cross-platform prepress studio and network print server built with **Tauri 2**, **Rust**, and **Svelte 5**, paired with a lightweight self-hosted LAN spooler (`keyplate-spooler`). Built for print shops, graphic studios, and operators who need deterministic PostScript/PDF output, accurate ICC color separation, and shared network queuing without proprietary lock-in.

## Screenshots

<p align="center">
  <img src="docs/screenshots/dashboard.png" width="100%" alt="Keyplate Dashboard & Job Center">
</p>

| Soft-Proof & Prepress Studio | Live SNMP Maintenance & Consumables |
|:---:|:---:|
| <img src="docs/screenshots/prepress-softproof.png" width="100%" alt="Prepress Soft-Proof"> | <img src="docs/screenshots/maintenance.png" width="100%" alt="Maintenance & Telemetry"> |
| **Network Scanner (eSCL & WSD)** | **Printers & Protocols Control** |
| <img src="docs/screenshots/scan.png" width="100%" alt="Network Scanner"> | <img src="docs/screenshots/settings-ipp.png" width="100%" alt="Settings & Protocols"> |

---

## Key Features

### Prepress & Color Engine
- **True CMYK ICC Separation (`moxcms`)**: sRGB / Display P3 / embedded ICC to FOGRA39, FOGRA29, or any system CMYK ICC profile, with Rendering Intent, Pure Black (K-only), and neutral gray preservation.
- **Live Soft-Proof Studio**: Single-plate inspection (`C`, `M`, `Y`, `K`), **3-zone TAC Heatmap** (amber / red / critical magenta) with live threshold slider and built-in TAC Guide.
- **Automatic PDF Preflight**: Inspects `MediaBox` / `TrimBox` / `BleedBox` (real bleed in mm), unembedded fonts, transparency/blend modes, spot inks, PDF/X tags, and RGB vs CMYK color spaces.
- **Imposition & Finishing**: Step & Repeat, N-up, Saddle-Stitch Booklets with spine creep, mirrored Auto-Bleed, pure-K PostScript 3 crop marks, **VDP sequential numbering (Cut & Stack)** with tear-off perforation, and front/back mechanical registration calibration.
- **ISO & ANSI/US Paper Standards**: `A4`, `A3`, `SRA3`, `A5`, `Letter`, `Legal`, `Tabloid (11x17")`, `Super B (13x19")`, `Statement`, and custom sizes.

### Network Spooler & Virtual IPP
- **Standalone or Shared LAN Mode**: Run standalone directly from desktop, or connect desktop, tablet, and mobile clients to one central spooler.
- **Virtual IPP Hold Queue (`/ipp/print`)**: Print from Windows, macOS, or Linux straight into Keyplate's **Hold Queue** for prepress inspection before releasing to paper.
- **Live SNMP Telemetry**: Real-time CMYK toner levels, OPC drums, developers, fuser/belt wear, trays, lifetime counters, and hardware alerts.
- **Role-Based Access Control (RBAC)**: Argon2id authentication, access requests, profile avatars, and CLI emergency admin reset.
- **Integrations**: Real-time SSE, Hot Folders, Accounting CSV, OpenAPI 3.1 (`/api/openapi.json`), and HMAC-SHA256 Webhooks.

### Network Scanner
- **eSCL (AirScan) & WSD-Scan (DPWS)**: Flatbed and ADF scanning directly into lossless multi-page PDFs with rotation and page reordering.

---

## Quick Start

### Download Desktop & Mobile Binaries
Download the latest release from [GitHub Releases](https://github.com/dddanydv/KeyPlate/releases):
- **Windows**: `Keyplate_1.0.0_x64-setup.exe` / `.msi` (or `arm64`)
- **macOS**: `Keyplate_1.0.0_aarch64.dmg`
- **Linux**: `.AppImage` / `.rpm`
- **Android**: `Keyplate-android-arm64.apk`

> **Note on Unsigned Binaries:**
> - **Windows**: Click *More info* -> *Run anyway* if Windows SmartScreen prompts.
> - **macOS**: If warned about an unidentified developer, run `xattr -cr /Applications/Keyplate.app`.

### Self-Hosted Spooler (Linux / Proxmox)
Download `keyplate-spooler-linux-x64-musl` from the release assets and run:
```bash
# Build static web UI (optional, serves the full Keyplate UI from the spooler)
npm --prefix apps/keyplate-ui run build

# Start spooler on LAN port 8740
./keyplate-spooler \
  --bind 0.0.0.0:8740 \
  --data-dir /var/lib/keyplate-spooler \
  --ui-dir /var/lib/keyplate-spooler/ui-dist
```

- **Virtual IPP Hold Queue**: `http://<SERVER-IP>:8740/ipp/print`
- **OpenAPI 3.1 Spec**: `http://<SERVER-IP>:8740/api/openapi.json`
- **Emergency Admin Reset**: `./keyplate-spooler --data-dir /var/lib/keyplate-spooler --reset-password admin --new-password NewSecurePassword`

---

## Roadmap & Community

- Full development plan: **[ROADMAP.md](ROADMAP.md)** (*[Versione Italiana](ROADMAP.it.md)*)
- Questions & ideas: **[GitHub Discussions](https://github.com/dddanydv/KeyPlate/discussions)** or **[Discord](https://discord.gg/YOUR_INVITE_CODE)**
- Want to add a printer YAML profile or translation? Read **[CONTRIBUTING.md](CONTRIBUTING.md)**.
- Security issues? See **[SECURITY.md](SECURITY.md)**.

Licensed under the **GNU General Public License v3.0 (GPLv3)**.