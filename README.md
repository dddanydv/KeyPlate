# Keyplate

> **English** · [Italiano](README.it.md)

**Open-source Studio Prepress, ICC/CMYK Soft-Proofing, PPD Control & Network Print Server.**

Keyplate is a cross-platform desktop application (Tauri 2 + Rust + Svelte 5) paired with a lightweight, self-hosted LAN print spooler (`keyplate-spooler`). Built for graphic studios, print shops and demanding operators who want deterministic PostScript/PDF output, accurate ICC color separation and modern network spooling without proprietary lock-in.

---

## Key Features

### Prepress & Color Engine
- **True CMYK ICC Separation (`moxcms`)**: sRGB / Display P3 / embedded ICC to FOGRA39, FOGRA29 or any system CMYK ICC profile, with Rendering Intent, Pure Black (K-only) and neutral gray preservation.
- **Live Soft-Proof Studio**: single-plate inspection (`C`, `M`, `Y`, `K`), 3-zone **TAC Heatmap** (amber / red / critical magenta) with live threshold slider and built-in **TAC Guide**.
- **Automatic PDF Preflight**: inspects `MediaBox` / `TrimBox` / `BleedBox` (real bleed in mm), unembedded fonts, transparency/blend modes, spot inks, PDF/X tags and RGB vs CMYK color spaces.
- **Imposition & Finishing**: Step & Repeat grids, N-up, Saddle-Stitch **Booklets** with spine creep, mirrored **Auto-Bleed**, pure-K PostScript 3 crop marks, **VDP sequential numbering (Cut & Stack)** with tear-off perforation and front/back mechanical registration calibration.
- **ISO & ANSI/US Paper Standards**: `A4`, `A3`, `SRA3`, `A5`, `Letter`, `Legal`, `Tabloid (11x17")`, `Super B (13x19")`, `Statement` and custom sizes.

### Printers, Protocols & Scanning
- **Dual Print Transport**: industrial **TCP RAW 9100** (PostScript Level 3 + PJL PDF Direct + full PPD parser & `*UIConstraints` validation) and **IPP Everywhere / AirPrint** driverless printing (no PPD required).
- **Modular YAML Hardware Catalog (`printers/*.yaml`)**: separates device capabilities, quirks and paper rules from UI code.
- **Network Scanner**: supports both **eSCL / AirScan** and **WSD-Scan (DPWS)** with multi-page PDF assembly, rotation and reordering.
- **Live SNMP Telemetry**: CMYK toner levels, drum/fuser wear, trays, counters and hardware alerts.

### Network Spooler (`keyplate-spooler`)
- **Standalone or Shared LAN Mode**: run standalone directly from desktop, or connect multiple Windows/macOS/Linux/mobile clients to one central spooler.
- **Virtual IPP Printer (`/ipp/print`)**: print from Windows, macOS, Linux or Android straight into Keyplate's **Hold Queue** for prepress inspection before releasing to paper.
- **Multi-User Auth & RBAC**: Argon2id password hashing, self-hosted access requests (`pending` -> Admin approval), role promotion/demotion (`Admin`, `Operator`, `Submitter`, `Viewer`), profile avatars and CLI emergency password reset (`--reset-password`).
- **Real-Time SSE, Hot Folders, Android PWA Share Target (`/share-target`), Accounting CSV, OpenAPI 3.1 (`/api/openapi.json`) & HMAC-SHA256 Webhooks**.

---

## Quick Start

### Desktop Development
```bash
# Run tests & clippy across all Rust crates
cargo test --workspace
cargo clippy --workspace --all-targets

# Launch the Tauri desktop app
npm --prefix apps/keyplate-ui install
npm --prefix apps/keyplate-ui run tauri dev
```

### Self-Hosted Spooler (Linux / Proxmox / Docker)
```bash
# Build static web UI (serves the full Keyplate UI from the spooler)
npm --prefix apps/keyplate-ui run build

# Run the spooler
keyplate-spooler \
  --bind 0.0.0.0:8740 \
  --data-dir /var/lib/keyplate-spooler \
  --ui-dir /var/lib/keyplate-spooler/ui-dist
```

- Virtual IPP Hold Queue endpoint: `http://<SERVER-IP>:8740/ipp/print`
- OpenAPI 3.1 specification: `http://<SERVER-IP>:8740/api/openapi.json`

### Emergency Admin Password Reset (Self-Hosted)
```bash
keyplate-spooler \
  --data-dir /var/lib/keyplate-spooler \
  --reset-password admin \
  --new-password NewSecurePassword
```

---

## Workspace Architecture

| Path | Description |
| :--- | :--- |
| `crates/keyplate-color` | ICC/CMYK color pipeline, GCR fallback, TAC limiting, soft-proof engine |
| `crates/keyplate-doc` | PostScript 3 image RIP, PDF preflight & PJL Direct, Step & Repeat, N-up, Booklet, VDP, duplex calibration |
| `crates/keyplate-ppd` | PPD parser and `*UIConstraints` validator |
| `crates/keyplate-job` | PostScript/PJL job assembly and diagnostic test pages |
| `crates/keyplate-net` | TCP RAW 9100, IPP Everywhere client, SNMP telemetry and LAN discovery |
| `crates/keyplate-scan` | eSCL / AirScan and WSD-Scan network acquisition + lossless JPEG-to-PDF |
| `crates/keyplate-core` | Configuration (`keyplate.toml`), presets, job history and YAML printer catalog |
| `apps/keyplate-ui` | Tauri 2 + Svelte 5 desktop & responsive web interface (EN / IT) |
| `apps/keyplate-spooler` | Axum network spooler, SSE, Virtual IPP server, RBAC auth, Accounting CSV, Webhooks & OpenAPI |
| `apps/keyplate-cli` | Command-line tool for scripting, profiling, IPP/SNMP inspection and batch jobs |
| `apps/keyplate-sim` | Virtual SNMP + TCP 9100 hardware simulator for CI and offline development |
| `printers/` | Community-extensible YAML printer hardware profiles |
| `locales/` | Bilingual YAML translation files (`en.yaml`, `it.yaml`) |

---

## Contributing & License

Contributions — especially new printer YAML profiles (`printers/`) and interface translations (`locales/`) — are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

Licensed under the **GNU General Public License v3.0 (GPLv3)**.