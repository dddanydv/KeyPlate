# Keyplate Roadmap

**English** · [Italiano](ROADMAP.it.md)

This document outlines the planned development milestones for **Keyplate** (`v1.0` -> `v2.0`). Priorities may evolve based on real-world print-shop testing and community feedback.

---

## v1.0.0 — Foundation Release (Completed)
- [x] Core CMYK/ICC prepress engine (`moxcms`), live Soft-Proofing, single-plate viewer & 3-zone TAC Heatmap
- [x] PDF Preflight, Imposition (Step & Repeat, N-up, Saddle-Stitch Booklet, VDP Cut & Stack)
- [x] Self-hosted LAN spooler (`keyplate-spooler`) with Virtual IPP Hold Queue (`/ipp/print`), SSE, RBAC, OpenAPI 3.1 & Webhooks
- [x] Network Scanner Workbench (eSCL / AirScan & WSD-Scan)
- [x] Live SNMP telemetry & machine maintenance monitoring
- [x] Cross-platform CI & Release artifacts (Windows x64/ARM64, macOS ARM64, Linux x64/musl, Android APK)

---

## v1.1 — Usability, Onboarding & Mobile Experience (Completed)
- [x] **Step 1 — Mobile Ergonomics & Swipe Drawer**
  - [x] Native-feeling left-to-right swipe gesture to open/close the navigation drawer with live finger tracking
  - [x] Mobile safe-area insets (`100dvh`, notch/gesture bar padding), comfortable touch targets, and scroll locking
- [x] **Step 2 — Personalized Setup Wizard & Experience Profiles (Basic vs Expert)**
  - [x] Guided first-run setup (language, experience profile, Standalone vs LAN Spooler, 1-click LAN printer discovery)
  - [x] Global **Basic** (office/quick print: hides CMYK plates, TAC, VDP, advanced imposition, raw settings) vs **Expert** (full prepress studio) UI profile, switchable anytime and mappable to RBAC roles
- [x] **Step 2b — Studio Precision UI, Liquid Toner Vials & Maintenance Overhaul**
  - [x] High-contrast neutral studio surfaces with 2px CMYK registration hairline and cohesive sidebar navigation icons
  - [x] Zero-flicker GPU-accelerated liquid-glass toner vials and aligned paper tray stack on Dashboard
  - [x] Precision Maintenance console with radial wear gauges, calibrated rulers, and interactive Service Priority bar
- [x] **Step 3 — Android Native Integration & Sharing**
  - [x] Explicit runtime permission requests for LAN access (`NEARBY_WIFI_DEVICES`) and notifications (`POST_NOTIFICATIONS`) + 62% safe-zone Adaptive Icons
  - [x] Native Android `ACTION_SEND` / `ACTION_SEND_MULTIPLE` / `ACTION_VIEW` intent filters ("Share with Keyplate" for PDFs and images with safe `content://` inbox copy)
  - [x] Automatic SNMP & LAN discovery routing through `/api/proxy/snmp` and `/api/proxy/discover` on Android (eliminates UDP `os error 1`)
  - [x] HTTPS deployment notes for PWA Web Share Target in Settings
- [x] **Step 4 — Cross-OS Virtual IPP Hold Queue Wizard**
  - [x] Automatic OS detection with custom queue naming in Settings + standalone scripts (`scripts/install-virtual-ipp.ps1`, `scripts/install-virtual-ipp.sh`)
  - [x] **Windows**: automated 1-click `Add-Printer` + `Microsoft IPP Class Driver` (with Windows 11 `-IppURL` fallback)
  - [x] **macOS & Linux**: automated CUPS driverless queue via `lpadmin -m everywhere`
  - [x] **Android & Zero-Config LAN**: RFC 6762/6763 mDNS / DNS-SD (`_ipp._tcp`, `_universal._sub._ipp._tcp`, `rp=ipp/print`) responder built into `keyplate-spooler` + guided mobile setup
- [x] **Step 4b — Branded Desktop Installer & Animated First-Run Setup**
  - [x] Custom branded Windows NSIS installer (`nsis-sidebar.bmp`, `nsis-header.bmp`, EN/IT selector, per-user/per-machine mode, LZMA) & polished macOS DMG drag-to-Applications layout
  - [x] Enhanced split-stage animated desktop onboarding (`WelcomeWizard`) with interactive Basic vs Expert live UI preview, animated network topology, and integrated Virtual IPP setup
- [x] **Step 5 — Local Notifications & Printer Catalog Expansion**
  - [x] Native Desktop & Android local notifications (`tauri-plugin-notification` + Web fallback) for completed jobs, print/SNMP alerts, and incoming Hold Queue documents, configurable in Settings
  - [x] Expanded community YAML hardware catalog (15 profiles across Brother, HP LaserJet Pro & Enterprise, Canon i-SENSYS & imageRUNNER, Epson WorkForce Enterprise, Konica Minolta bizhub, Kyocera ECOSYS & TASKalfa, Ricoh IM, Xerox VersaLink & AltaLink)

---

## v1.2 — Production RIP ("Anti-Fiery") & Free Distribution
- [ ] **Spot Colors & Color Calibration**
  - [ ] Spot / Pantone ink detection and Lab -> CMYK mapping with overprint preview
  - [ ] Per-media linearization / calibration curves and CGATS measurement import (e.g. ArgyllCMS)
- [ ] **Production Workflow & Prepress Tools**
  - [ ] Hot Folders with full job tickets (media preset + ICC + imposition) and reprint archive
  - [ ] Exportable PDF Preflight Audit Reports (print-readiness & PDF/A checks)
  - [ ] Interactive visual spine-creep calibration tool for saddle-stitch booklets
- [ ] **Open Distribution Channels & Localization**
  - [ ] **Android**: stable release keystore signing via GitHub Secrets + F-Droid compatibility assessment
  - [ ] **Linux**: Flatpak (Flathub) & AppImage with proper LAN/SNMP permissions
  - [ ] **Windows**: open-source code signing application via SignPath Foundation
  - [ ] Additional UI languages (`de`, `fr`, `es`)

---

## v2.0 — Large Format & Roll Engine ("Anti-Caldera" Open)
- [ ] **Roll Media & 2D Nesting Engine (Rust)**
  - [ ] Roll media catalog (24"-64" widths) with live area (m²) and waste calculation
  - [ ] Automated 2D rectangular/shape nesting to minimize roll waste
  - [ ] Multi-panel tiling with configurable overlaps, bleed, and assembly labels
  - [ ] Automated grommet / eyelet and hem marks for banners
- [ ] **Open-Protocol Plotters & CutContour Bridge**
  - [ ] Direct output to open-protocol plotters supporting PDF, PostScript, IPP, or HP-GL/2 (e.g. HP DesignJet, Canon imagePROGRAF, Epson SureColor T-series)
  - [ ] Nested roll PDF export preserving vector `CutContour` spot paths for entry-level vendor RIPs (e.g. VersaWorks, RasterLink)

---

Want to help shape upcoming milestones? Open a thread in [GitHub Discussions](https://github.com/dddanydv/KeyPlate/discussions) or submit a printer profile via our [Issue Templates](https://github.com/dddanydv/KeyPlate/issues/new/choose).