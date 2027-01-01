# KeyPlate Roadmap

**English** · [Italiano](ROADMAP.it.md)

This roadmap defines the engineering plan to evolve **KeyPlate** from a rapid `v1.x` prototype into a mathematically sound, production-grade, maintainable open-source prepress and print-management platform.

Priorities follow strict engineering criticality (**P0 → P3**) derived from our repository-wide audit ([`AUDIT.md`](AUDIT.md)). No feature is considered complete until its mathematical/protocol invariants and automated tests pass in CI.

---

## Historical Baseline

### v1.0.0 — Initial Prototype (Completed)
- [x] Initial CMYK/ICC pipeline (`moxcms`), Soft-Proof preview, single-plate viewer & TAC heatmap
- [x] Step & Repeat, N-up, Saddle-Stitch Booklet, and VDP Cut & Stack prototypes
- [x] Standalone LAN spooler (`keyplate-spooler`) with Virtual IPP Hold Queue, SSE, RBAC, OpenAPI 3.1 & Webhooks
- [x] Network Scanner Workbench (eSCL / AirScan & WSD-Scan) and SNMP telemetry
- [x] Multi-platform GitHub Actions build matrix (Windows x64/ARM64, macOS ARM64, Linux x64/musl, Android APK)

### v1.1.x — UI Overhaul, Onboarding & Field Validation (Completed with Known Regressions)
- [x] Mobile swipe drawer, Basic vs Expert profiles, animated `WelcomeWizard`, liquid-glass toner vials & Maintenance console
- [x] Cross-OS Virtual IPP Hold Queue setup wizard + mDNS/DNS-SD responder
- [x] Expanded community YAML printer catalog (15 profiles across major vendors)
- [x] Self-update infrastructure prototypes (Desktop, Android, Linux AppImage & Spooler)
- [!] **Field & Audit findings:** `v1.1.1` testing exposed critical P0 defects (310 MB unstripped Android APK, fragile Android permissions/share/lifecycle, missing TLS on client/network crates, spooler fail-open auth & IPP/URF issues, and mathematical/PDF pipeline flaws). All are scheduled for root-cause remediation below.

---

## Phase 0 — Full Technical, Mathematical & Architectural Audit (Completed)
- [x] Read-only line-by-line audit of workspace packaging, `keyplate-color`, `keyplate-doc`, `keyplate-job`, `keyplate-ppd`, `keyplate-net`, `keyplate-core`, and `keyplate-spooler`
- [x] Publish [`AUDIT.md`](AUDIT.md) with file/line references, failure modes, remediation designs, and honest competitive matrix (vs CUPS, SavaPage, Passermark, Fiery, Caldera)
- [x] Re-baseline `ROADMAP.md` & `ROADMAP.it.md` to prioritize P0 platform/security stability, signing/distribution, and mathematical correctness before new prepress features

---

## v1.2.0 — Platform Hardening, Signed Updates & Open Distribution (P0)
*Goal: Eliminate every field-blocking defect on Android, Desktop, and Spooler, and establish trusted, verifiable distribution channels early.*

### 1. Build Hygiene, Security & TLS Everywhere
- [ ] Configure workspace `[profile.release]` (`strip = "symbols"`, `lto = "thin"`, `codegen-units = 1`) and replace `tokio` `"full"` with minimal required features
- [ ] Enable platform-appropriate TLS (`rustls-tls` on Linux/Android, `native-tls` on Windows/macOS) across `keyplate-spooler`, `keyplate-net`, `keyplate-scan`, and `keyplate-ui`
- [ ] Remove `unsafe { std::env::set_var(...) }` in `src-tauri/src/lib.rs` (use `OnceLock` path injection)
- [ ] Enable a strict Content Security Policy (CSP) in `tauri.conf.json` and fix `tauri.windows.conf.json` NSIS language override (restore EN/IT selector)
- [ ] Clean repository hygiene (remove empty stub files / runtime cache files, compress oversized documentation PNGs)

### 2. Native Android Plugin & Lifecycle Overhaul
- [ ] Shrink Android APK from **310 MB to < 40 MB** (verified automatically by a CI size gate)
- [ ] Replace `scripts/android-patch.py` (`FileObserver`, temp JSON bridges, `Process.killProcess()`) with a proper **native Tauri Android plugin** (Kotlin `@TauriPlugin` / JNI)
- [ ] Fix runtime permissions (`NEARBY_WIFI_DEVICES`, `POST_NOTIFICATIONS`) with proper Android notification channels and zero process-killing
- [ ] Fix Activity lifecycle / standby behavior (preserve app state across Home/task-switcher without cold restarts)
- [ ] Fix native `ACTION_SEND` / `ACTION_SEND_MULTIPLE` / `ACTION_VIEW` sharing from Android Gallery, Files, and PDF viewers
- [ ] Implement reliable in-app APK upgrade via `PackageInstaller` + `canRequestPackageInstalls()` check, strictly incrementing `versionCode`, and verified release signing

### 3. Spooler P0 Security & Stability
- [ ] Fix fail-open vulnerability on corrupted `users.json` / `index.json` (fail-closed + `.bak` recovery + `fsync` + `0600` Unix permissions)
- [ ] Stream IPP uploads directly to disk (eliminate 1 GB RAM double-buffering and blocking I/O on Tokio)
- [ ] Enforce authentication/isolation policy on `/ipp/print` and resolve `image/urf` mismatch between mDNS and IPP server
- [ ] Upgrade Spooler self-update with SHA-256 verification, HTTPS CI smoke tests, and optional synchronized `ui-dist` Web UI update

### 4. Cryptographically Signed Updates & Distribution Channels
- [ ] **Desktop Auto-Updater:** migrate Windows/macOS/Linux desktop updates to `tauri-plugin-updater` with `minisign` signature verification and signed `latest.json` manifest
- [ ] **Windows Signing:** apply and integrate free open-source code signing via **SignPath Foundation**
- [ ] **Linux Packaging:** ship **Flatpak** (Flathub-ready manifest with explicit LAN/SNMP/mDNS portals) alongside signed **AppImage**
- [ ] **Android Open Distribution:** publish signed release APK + self-hosted **F-Droid / IzzyOnDroid** compatible metadata and **Obtainium** config *(note: official F-Droid Main requires removing precompiled PDFium binaries — tracked in v2.0)*

**Acceptance Criteria & Tests:** Automated CI check for APK `< 40 MB`, `apksigner verify`, and `N -> N+1` upgrade without uninstall on Android, Windows, Linux, and Alpine LXC Spooler; HTTPS integration tests on all targets; spooler fail-closed startup tests on corrupted JSON.

---

## v1.3.0 — Mathematical Rigor, Color Science & Graphics Engine (P0 / P1)
*Goal: Make every color conversion, PDF preflight check, and geometric transform mathematically sound, documented, and scientifically verified.*

### 1. Validated Color Management (`keyplate-color`)
- [ ] Validate RGB→CMYK, CMYK→CMYK, and CMYK→sRGB transforms against **LittleCMS 2** reference vectors (FOGRA39/CGATS color patches) with documented `ΔE00` error bounds
- [ ] Implement Black Point Compensation (BPC) for Relative Colorimetric transforms (verify `moxcms` BPC parity or integrate `lcms2` where required)
- [ ] Fix grayscale conversion and tonal adjustments to operate in **linearized RGB (sRGB EOTF)** with press tone-curve mapping
- [ ] Replace discontinuous `r == g && g == b` pure-gray override with object-aware black/gray preservation or smooth `C^1` chroma-weighted blending around `C*_ab = 0`
- [ ] Redesign TAC limiting: honor native ICC TAC by default; use CMYK→CMYK ICC/DeviceLink or constrained GCR exchange with sum-preserving rounding for forced pass-through limits
- [ ] Remove misleading `"GCR calibrato"` label from unprofiled fallback; composite alpha onto paper white `(255, 255, 255)`; wire native CMYK images through `convert_cmyk_to_cmyk`; fail explicitly on missing configured ICC
- [ ] Replace description-string profile matching with **ICC Profile ID / SHA-256**; fix checked integer arithmetic and full-file TIFF IFD parsing

### 2. Structural PDF Engine & Geometry (`keyplate-doc` & `keyplate-job`)
- [ ] Replace string-scanning PDF preflight (`pdf.rs`) with a structural **ISO 32000** parser resolving `xref`, `/ObjStm`, `/Pages`, `/Resources`, `/OutputIntents`, font embedding, transparency, and exact floating-point `MediaBox`/`TrimBox`/`BleedBox`/`CropBox`
- [ ] Introduce a true **vector PDF-to-PDF** pipeline (Form XObjects) for imposition, marks, bleed, and VDP without destructive sRGB rasterization; evaluate native CMYK rasterization (optional Ghostscript/MuPDF backend) and remove silent `7200`/`4800 px` DPI caps
- [ ] Fix `auto_bleed` + `ActualSize` layout scaling bug (`image.rs`, `pdf_render.rs`), single-axis fixed dimension distortion (`impose.rs`), and booklet creep clipping (`booklet.rs`)
- [ ] Fix geometric sign convention on the Duplex Calibration Target (`calibration.rs`) for both `LongEdge` and `ShortEdge` flips
- [ ] Open PDF documents once per job instead of per page, stream PostScript output without giant RAM buffers, deduplicate PS/blit code, and fix PJL injection (`\x1B` filtering) + brand-specific PJL isolation

### 3. Scientific Verification Suite
- [ ] Numerical reference tests for colorimetry (`ΔE00` vs LittleCMS 2) and linear/gamma transfer functions
- [ ] Property-based testing (`proptest`) for imposition geometry, bleed invariants, booklet signatures, and duplex registration transforms
- [ ] Fuzz targets (`cargo-fuzz`) for ICC tag parsing, PDF inspection, PPD parsing, and IPP binary frames
- [ ] Deterministic golden-image rendering tests in CI on a real-world PDF/image regression corpus

**Acceptance Criteria & Tests:** Zero P0/P1 defects open in `keyplate-color` and `keyplate-doc`; reference color patches within declared `ΔE00` bounds; real-world PDF 1.5+ `/ObjStm` corpus passes structural preflight; deterministic golden-image checks green in CI.

---

## v1.4.0 — Production Spooler, Standards Compliance & OpenPrinting PPD (P1)
*Goal: Scale `keyplate-spooler` reliably to multi-printer, multi-user print shops and complete standards-compliant PPD/IPP/SNMP handling.*

### 1. Standards-Compliant PPD & OpenPrinting On-Demand
- [ ] Complete `keyplate-ppd` parser: section-aware `*OrderDependency` (`JCLSetup`/`DocumentSetup`/`PageSetup`), `<hex>` decoding in JCL/PS invocation strings, `*LanguageEncoding` UTF-8 handling, `*ImageableArea`/`*PaperDimension`, `*JCL` emission in `keyplate-job`, and full constraint validation with unit & fuzz tests
- [ ] **OpenPrinting PPD On-Demand:** search and fetch individual `.ppd` drivers on demand from Settings (6,700+ validated models, `0 KB` bundled overhead)
- [ ] **Spooler Config Sync:** synchronize printer profiles, ICC assignments, and paper presets from `keyplate-spooler` to connected Desktop and Android clients

### 2. Multi-Printer Concurrency, IPP Conformance & Security Hardening
- [ ] Per-printer concurrent worker pool (eliminate head-of-line blocking) with mid-stream job cancellation (`CancellationToken`) and outbound IPP/IPPS backend alongside Raw 9100 (with write/shutdown timeouts)
- [ ] Unify IPP binary codec (`keyplate-net` + `keyplate-spooler`) with RFC 8010/8011 Collection support (`media-col`), accurate `queued-job-count`/`job-state-reasons`, and persistent IPP job mapping
- [ ] Fix missing `emit_changed()` on `SpoolStore::update_job` for real-time SSE; persist mDNS UUID across reboots and send RFC 6762 goodbye packets (`TTL=0`) on shutdown
- [ ] Harden auth & webhooks: offload Argon2 to `spawn_blocking`, eliminate login timing oracle, add rate limiting, key job/accounting ownership by immutable `user_id`, add SSRF protection and exponential retry on webhooks
- [ ] Fix Accounting accuracy (track true page count & structured color mode + neutralize CSV formula injection)
- [ ] Audit `crates/keyplate-net/src/snmp.rs`, `crates/keyplate-scan/*`, and unify `keyplate-core::KeyplateEngine` with `keyplate-ui`

**Acceptance Criteria & Tests:** Concurrent multi-printer integration tests (stalled printer A does not block printer B); RFC 8010/8011 IPP compliance tests (including `media-col`); `keyplate-ppd` unit + fuzz suite green across real vendor PPDs; accurate page accounting verified on multi-page PDFs.

---

## v1.5.0 — Complete Prepress Studio ("Anti-Fiery" Feature Set) (P2)
*Goal: Deliver complete, technically rigorous prepress capabilities on top of the verified v1.2—v1.4 foundation.*

- [ ] **Spot Colors & Separations:** detect PDF `/Separation` and `/DeviceN` spot inks (Pantone/custom), Lab→CMYK mapping, and simulated Overprint / Knockout preview in Soft-Proof Studio
- [ ] **Media Calibration & Linearization:** per-media TVI / linearization curves and CGATS spectrophotometer measurement import (e.g. ArgyllCMS)
- [ ] **Production Hot Folders & Costing:** Hot Folders with full Job Tickets (media + ICC + imposition), robust file-stability detection, reprint archive, and click-cost estimation in Accounting
- [ ] **Preflight Audit Reports & Print-Ready PDF:** exportable PDF/HTML Preflight conformance reports (PDF/X-1a / PDF/X-4 readiness checks) and print-ready PDF export preserving boxes, bleed, and output intents
- [ ] **Advanced Imposition & Spine-Creep Calibrator:** caliper-based interactive spine-creep calibrator for booklets, multi-signature layouts, registration/color-bar marks, and CSV-driven VDP with vector barcodes/QR codes
- [ ] **Localization:** add German (`de`), French (`fr`), and Spanish (`es`) UI translations verified by `check:locales`

**Acceptance Criteria & Tests:** Validated against a test corpus of spot-color, overprint, multi-signature, and transparency-heavy PDFs; geometric accuracy verified to `±0.1 mm`; zero untranslated locale keys in CI.

---

## v2.0.0 — Performance Engineering, Large Format & Full F-Droid Main (P3)
*Goal: Measured performance optimization, roll-fed large-format capabilities, and 100% source-built Android eligibility.*

- [ ] **Measured Performance & Optional GPU:** establish `criterion` benchmarks for rasterization, ICC separation, and soft-proofing; evaluate `wgpu` acceleration **only** where benchmarks prove net speedup while maintaining bit-exact / tolerance-verified colorimetric determinism
- [ ] **Roll Media & 2D Nesting Engine ("Anti-Caldera" Open):** 24"—64" roll catalog with live area (`m²`) and waste metrics, 2D rectangular/shape nesting, multi-panel poster tiling with overlap/bleed/assembly labels, and automated grommet/hem marks
- [ ] **Open-Protocol Plotters & CutContour Bridge:** direct output to open-protocol plotters (PDF, PostScript, IPP, HP-GL/2) and nested roll PDF export preserving vector `CutContour` spot paths
- [ ] **F-Droid Main Eligibility:** remove precompiled native `.so` downloads from the Android build (pure-source renderer / Android `PdfRenderer` backend) to satisfy F-Droid reproducible-from-source policy
- [ ] **Stable v2 Documentation & API:** complete `docs/ARCHITECTURE.md`, mathematical specification notes, and versioned Spooler OpenAPI v2 contract

**Acceptance Criteria & Tests:** Reproducible `criterion` benchmark reports before/after optimization; zero regressions on golden-image and colorimetric reference suites; clean from-source Android build check.

---

Want to contribute? Review [`AUDIT.md`](AUDIT.md), open a thread in [GitHub Discussions](https://github.com/dddanydv/KeyPlate/discussions), or submit test PDFs/PPDs via [Issues](https://github.com/dddanydv/KeyPlate/issues/new/choose).