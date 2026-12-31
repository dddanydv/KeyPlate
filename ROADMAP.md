# Keyplate Roadmap

**English** · [Italiano](ROADMAP.it.md)

This document outlines the planned development milestones for **Keyplate** (`v1.0` -> `v1.2`). Priorities may evolve based on community feedback and hardware contributions.

---

## v1.0.0 — Stable Release (Completed)
- [x] Core CMYK/ICC prepress engine (`moxcms`), live Soft-Proofing, single-plate viewer & 3-zone TAC Heatmap
- [x] PDF Preflight, Imposition (Step & Repeat, N-up, Saddle-Stitch Booklet, VDP Cut & Stack)
- [x] Self-hosted LAN spooler (`keyplate-spooler`) with Virtual IPP Hold Queue (`/ipp/print`), SSE, RBAC, OpenAPI 3.1 & Webhooks
- [x] Network Scanner Workbench (eSCL / AirScan & WSD-Scan)
- [x] Live SNMP telemetry & machine maintenance monitoring
- [x] Cross-platform CI & Release artifacts (Windows x64/ARM64, macOS ARM64, Linux x64/musl, Android APK)

---

## v1.1 — Mobile Experience, Cross-OS Virtual IPP & Printer Catalog
- [ ] **Android Native Sharing & Permissions**
  - [ ] Explicit runtime permission requests for LAN access and notifications
  - [ ] Native Android `ACTION_SEND` / `ACTION_SEND_MULTIPLE` intent filters ("Share with Keyplate" for PDFs and images)
  - [ ] Automatic SNMP/discovery routing through `/api/proxy/snmp` on Android (eliminates UDP `os error 1`)
  - [ ] HTTPS deployment documentation for PWA Web Share Target
- [ ] **Cross-OS Virtual IPP Printer Installer / Wizard**
  - [ ] Automatic OS & version detection with custom queue naming directly from Settings or helper scripts
  - [ ] **Windows**: automated setup via `Add-Printer` + `Microsoft IPP Class Driver`
  - [ ] **macOS & Linux**: automated CUPS queue creation via `lpadmin` (`-m everywhere`)
  - [ ] **Android & Zero-Config LAN**: mDNS / DNS-SD (`_ipp._tcp`, `rp=ipp/print`) announcement from `keyplate-spooler` + guided mobile print workflow
- [ ] **Local Notifications & Webhook Alerts**
  - [ ] Desktop and Android notifications for completed jobs, print/SNMP errors, and incoming Hold Queue documents
- [ ] **Hardware Catalog Expansion (`printers/*.yaml`) & Smart Hot Folders**
  - [ ] Vetted community YAML profiles for Brother, HP LaserJet, Canon, Epson WorkForce, Ricoh IM, Xerox, and Kyocera ECOSYS
  - [ ] Preset-bound Hot Folders with automated ICC profiles

---

## v1.2 — Distribution, Free Code Signing & Advanced Prepress
- [ ] **Free & Open Distribution Channels**
  - [ ] **Android**: stable release keystore signing via GitHub Secrets + F-Droid compatibility assessment (reproducible native dependency packaging)
  - [ ] **Linux**: Flatpak (Flathub) & AppImage packaging with proper LAN/SNMP permissions
  - [ ] **Windows**: open-source code signing application via SignPath Foundation
  - [ ] **macOS**: streamlined DMG distribution and Gatekeeper guide
- [ ] **Advanced Prepress & Localization**
  - [ ] Exportable PDF Preflight Audit Reports (print-readiness & PDF/A checks)
  - [ ] Interactive visual spine-creep calibration tool for saddle-stitch booklets
  - [ ] Additional UI languages (`de`, `fr`, `es`)

---

Want to help shape the next release? Open a topic in [GitHub Discussions](https://github.com/dddanydv/KeyPlate/discussions) or submit a printer profile using our [Issue Templates](https://github.com/dddanydv/KeyPlate/issues/new/choose).