# KeyPlate — Technical, Mathematical & Architectural Audit

- **Baseline audited:** `v1.1.1` (workspace Rust 2024, Tauri 2, `keyplate-spooler`)
- **Methodology:** Read-only line-by-line inspection across workspace build config, `keyplate-color`, `keyplate-doc`, `keyplate-job`, `keyplate-ppd`, `keyplate-net`, `keyplate-core`, `keyplate-spooler`, and Android/Tauri packaging.
- **Pending deeper audit (before refactoring those modules):** `crates/keyplate-net/src/snmp.rs`, `crates/keyplate-scan/*`, `apps/keyplate-ui/src-tauri/src/{print_cmd,preview,settings_cmd}.rs`.

---

## 1. Confirmed Critical Defects (P0)

### P0-01 — Unstripped 296 MB Android Native Library (`310.16 MB` APK)
- **Location:** `Cargo.toml` (missing `[profile.release]`), `Keyplate-android-arm64.apk` (`v1.1.1` artifact).
- **Problem:** ZIP inspection of `Keyplate-android-arm64.apk` (`310.16 MB`) shows `lib/arm64-v8a/libkeyplate_ui_lib.so` occupies `296.02 MB` uncompressed (`95.4%` of the APK), while `libpdfium.so` is `6.42 MB` and all `.dex` + resources total `< 8 MB`.
- **Impact:** Slow/failing in-app updates and aggressive background process termination on Android/One UI (app restarts from scratch on Home/resume).
- **Remediation:** Add explicit `[profile.release]` (`strip = "symbols"`, `lto = "thin"`, `codegen-units = 1`), narrow `tokio` features (drop `"full"`), and verify APK size `< 40 MB` in CI.

### P0-02 — Fragile Android Native Lifecycle, Permissions, Share & Updater Architecture
- **Location:** `scripts/android-patch.py`, `apps/keyplate-ui/src-tauri/src/lib.rs` (`take_pending_shared_files`), `apps/keyplate-ui/src-tauri/src/settings_cmd.rs`.
- **Problem:** Kotlin→Rust IPC relies on temp JSON files (`pending-apk-download.json`, `pending-shared-files.json`) and `FileObserver`; permissions trigger `finishAffinity()` + `Process.killProcess()` combined with `launchMode="singleTask"`; APK installer lacks `canRequestPackageInstalls()` check and signing/versionCode upgrade verification.
- **Impact:** Broken "Share with Keyplate", manual permission revoke/re-grant loop, "App not installed" upgrade failures, and full cold restart when backgrounded.
- **Remediation:** Replace `android-patch.py` hacks with a dedicated native Tauri Android plugin (Kotlin `@TauriPlugin` + JNI commands), remove `Process.killProcess()` and `FileObserver`, use standard `PackageInstaller` / `canRequestPackageInstalls()`, and verify `N -> N+1` APK signature & `versionCode` in CI.

### P0-03 — Missing TLS Backend in Client, Network & Scan Crates
- **Location:** `Cargo.toml`, `apps/keyplate-ui/src-tauri/Cargo.toml`, `crates/keyplate-net/Cargo.toml`, `crates/keyplate-scan/Cargo.toml`.
- **Problem:** Workspace `reqwest` sets `default-features = false, features = ["charset"]` without enabling TLS for `keyplate-ui`, `keyplate-net`, or `keyplate-scan`.
- **Failure Mode:** Any `https://` spooler, AirScan eSCL over HTTPS (443), or IPPS printer fails immediately with `invalid URL, scheme is not http`.
- **Remediation:** Enable platform-appropriate TLS (`rustls-tls` on Linux/Android, `native-tls` on Windows/macOS) across all HTTP crates and add HTTPS integration tests in CI.

### P0-04 — ICC CMYK Transform Unverified + Missing Black Point Compensation (BPC)
- **Location:** `crates/keyplate-color/src/icc.rs:437-448, 529-540, 898-910`; `crates/keyplate-color/src/softproof.rs:31-42`.
- **Problem:** All `moxcms` transforms run with `TransformOptions::default()` (no BPC) and pass `Layout::Rgba` for 4-channel CMYK buffers. The only `moxcms` test (`icc.rs:898-910`) tests sRGB → Display P3 (RGB→RGB), never CMYK.
- **Mathematical / Technical Flaw:** Relative Colorimetric without BPC clips source shadows (`L* = 0`) to press black (`L* ~ 14-22`), crushing shadow detail. Without reference CMYK tests, channel ordering or ICC inversion bugs go undetected.
- **Remediation:** Validate RGB→CMYK, CMYK→CMYK, and CMYK→sRGB transforms against **LittleCMS 2** reference vectors (FOGRA39/CGATS patches) with explicit `ΔE00` bounds, and implement/verify BPC (or adopt `lcms2` where prepress conformance requires it).

### P0-05 — Photometrically Invalid Grayscale & Discontinuous "Preserve Pure Gray/Black"
- **Location:** `crates/keyplate-color/src/icc.rs:618-623, 691-705`.
- **Problem:** `convert_rgb_to_grayscale_cmyk` applies linear Rec.709 coefficients `(0.2126, 0.7152, 0.0722)` directly to gamma-encoded sRGB bytes and sets `K = 255 - luma`. `apply_prepress_rules` forces `if r == g && g == b { CMYK = [0, 0, 0, 255 - r] }`.
- **Mathematical Flaw:** Rec.709 luminance weights require linearized RGB (sRGB EOTF), and `K = 1 - R'` ignores both sRGB transfer curvature and press dot gain (TVI). Moreover, forcing exact `R == G == B` pixels onto pure K while adjacent `(128, 128, 127)` pixels go through the ICC LUT creates a discontinuous transfer function along the neutral axis, causing harsh banding/blotches in gradients and photographic shadows.
- **Remediation:** Linearize sRGB before luminance/CIE `L*` computation, map `L* -> K` through the destination profile's neutral/K tone curve, and restrict hard K-preservation to vector/text objects (or use a smooth `C^1` chroma-weighted blend around `C*_ab = 0` for rasters).

### P0-06 — Linear CMY Scaling for TAC Limiting Causes Hue Shift, Lightening & Rounding Overflow
- **Location:** `crates/keyplate-color/src/icc.rs:581-597, 707-723, 876`.
- **Problem:** When `C + M + Y + K > limit`, K is kept constant and `(C, M, Y)` are linearly scaled by `(limit - K) / (C + M + Y)`.
- **Mathematical Flaw:** Removing CMY without replacing the achromatic component with K (GCR exchange) lightens shadows and shifts hue due to non-linear ink trapping/Neugebauer behavior. If `K > limit` (for `limit < 100%`), K is never clamped. Independent `.round()` calls can exceed `limit` (test at line 876 had to relax `<= 765` to `<= 766`). Applying an arbitrary post-clamp after a calibrated ICC LUT degrades profile accuracy.
- **Remediation:** Respect native ICC profile TAC when an output ICC is active; for forced TAC reduction (e.g. CMYK pass-through from 330% to 280%), use CMYK→CMYK ICC/DeviceLink re-separation or constrained GCR exchange with sum-preserving rounding.

### P0-07 — Uncalibrated Fallback Misrepresented as "Calibrated GCR" + Alpha Corruption
- **Location:** `crates/keyplate-color/src/icc.rs:137, 634-676`; `crates/keyplate-color/src/preflight.rs:68`; `crates/keyplate-color/src/softproof.rs:46-57`; `crates/keyplate-doc/src/image.rs:86`.
- **Problem:**
  1. Naive `C0 = 1 - R'`, `K = 0.85 * min(C0, M0, Y0)` is labeled `"GCR calibrato"` in code and preflight UI, and `softproof.rs` inverts it via ideal `R = (1 - C)(1 - K)` hiding all out-of-gamut clipping.
  2. Both `convert_image_file_to_cmyk` (`icc.rs:638`) and `prepare_image_postscript` (`image.rs:86`) call `image::open(path)?.to_rgb8()`, silently flattening transparent PNG/WebP backgrounds to **solid black `(0, 0, 0)`**, destroying native CMYK TIFF/JPEG separations (rendering `convert_cmyk_to_cmyk` dead code in the document pipeline), and truncating 16-bit images to 8-bit.
- **Remediation:** Label unprofiled conversion explicitly as uncalibrated approximation (or ship an open-source reference CMYK ICC profile), composite alpha onto paper white `(255, 255, 255)` before separation, and wire native CMYK images directly through `convert_cmyk_to_cmyk`.

### P0-08 — "Calibrated RIP" Destroys Native CMYK, Vector Text & Requested DPI via sRGB Round-Trip
- **Location:** `crates/keyplate-doc/src/pdf_render.rs:117-199, 235-279, 360-411`; `booklet.rs:453-464`; `nup.rs:322, 358, 419`.
- **Problem:** All PDF RIP pipelines rasterize via PDFium to 8-bit sRGB RGBA, composite alpha in non-linear sRGB (`pdf_render.rs:184-186`), cap resolution silently at `7200 px` (`4800 px` in N-up — degrading SRA3 @ 600 DPI from `10630 px` to ~406 DPI), and re-separate to CMYK.
- **Impact:** Native CMYK PDFs undergo destructive `CMYK -> sRGB -> CMYK` gamut clipping; anti-aliased vector black text produces CMY halos around edges because gray border pixels miss `r == g == b == 0`.
- **Remediation:** Introduce a true vector PDF-to-PDF imposition/bleed/VDP path (Form XObjects) and evaluate native CMYK rasterization (e.g. optional Ghostscript/MuPDF CMYK backend) while explicitly documenting sRGB rasterization limits wherever PDFium is used.

### P0-09 — String-Scanning PDF Preflight Fails on ISO 32000 Compressed Object Streams (`/ObjStm`)
- **Location:** `crates/keyplate-doc/src/pdf.rs:138-171, 263-366, 483-714`.
- **Problem:** `inspect_pdf_bytes` runs `String::from_utf8_lossy(bytes)` over the entire binary PDF (up to 3× RAM expansion) and searches literal substrings (`/Type /Page`, `/MediaBox`, `/FontDescriptor`, `/SMask`, `/Encrypt`).
- **Failure Mode:** Modern PDF 1.5+ files (InDesign, Acrobat, Chrome, LibreOffice) store page/font dictionaries inside Flate-compressed `/ObjStm` streams: preflight silently reports 0 pages, 0 unembedded fonts, and no transparency. Indirect `/MediaBox 14 0 R` fails; `extract_first_mediabox_mm` rounds physical dimensions to integer millimeters (`215.9 x 279.4 mm` becomes `216 x 279 mm`).
- **Remediation:** Replace text scanning with a proper structural PDF parser (`lopdf` or object-level PDFium/MuPDF inspection) resolving `xref`, `/ObjStm`, `/Pages` tree, `/Resources`, and exact floating-point page boxes.

### P0-10 — Geometry Bug on `auto_bleed` + `ActualSize` and Sign Error on Duplex Calibration Target
- **Location:** `crates/keyplate-doc/src/image.rs:107-125`; `pdf_render.rs:253-274, 384-406`; `calibration.rs:80-86, 90-101, 240-243`.
- **Problem:**
  1. `image.rs` and `pdf_render.rs` compute `SheetLayout` *before* `expand_with_mirror_bleed`, then draw the expanded image into the original `draw_w_pt x draw_h_pt`, shrinking the artwork inside the Trim Box instead of bleeding outward.
  2. `calibration.rs` instructs operators to look from the front side through backlight and enter the opposite of the magenta cross offset. Under standard Long-Edge duplex flipping, the back-side `+X` axis maps to `-X` on the front, inverting the required X correction sign (and inverting Y on Short-Edge flip).
- **Remediation:** Account for `2 * bleed_mm` in layout before draw calculation and model front-to-back rigid flip transforms (`LongEdge` vs `ShortEdge`) explicitly with geometric unit tests.

### P0-11 — Spooler Fail-Open Auth Vulnerability on Corrupted `users.json`
- **Location:** `apps/keyplate-spooler/src/auth.rs:148-153, 175-183`; `store.rs:69-74`.
- **Problem:** If `users.json` exists but fails JSON deserialization, `unwrap_or_default()` loads an empty user list, silently switching `auth_mode()` from `"multiuser"` to `"open"` and granting unauthenticated **`Role::Admin`** (including remote binary self-update) to the entire LAN. `index.json` has the same silent data-loss pattern.
- **Remediation:** Fail closed on startup if existing state files fail to parse, maintain rotating `.bak` snapshots, and write with `fsync` + `0600` permissions on Unix.

### P0-12 — Unauthenticated `/ipp/print`, 1 GB RAM Spike & Broken AirPrint/Android URF
- **Location:** `apps/keyplate-spooler/src/ipp_server.rs:92-120, 263-274, 323, 336, 360-388, 511`; `mdns.rs:176, 180`.
- **Problem:**
  1. `/ipp/print` bypasses authentication even in `multiuser` mode (`OP_GET_JOBS`, `OP_CANCEL_JOB`, and `requesting-user-name` spoofing are open to any LAN host).
  2. `to_bytes` + `bytes[pos..].to_vec()` buffers up to `2 x 512 MB = 1 GB` in RAM per job, followed by blocking `std::fs::write` on the Tokio runtime.
  3. `mdns.rs` advertises `image/urf` (`URF=W8,SRGB24,CP1,RS300`), but `ipp_server.rs` neither advertises nor decodes URF and saves URF payloads as corrupted `.pdf` files.
- **Remediation:** Stream IPP document payloads directly to disk, support IPP authentication/isolation policy, and either remove `image/urf` from mDNS TXT records or implement proper Apple Raster (URF) decoding.

### P0-13 — Incorrect Accounting Page Counts, Fragile Color Heuristic & CSV Injection
- **Location:** `apps/keyplate-spooler/src/accounting.rs:89, 214-234`.
- **Problem:** `estimated_pages` is hardcoded to `copies` (an 80-page PDF × 2 copies is billed as 2 pages instead of 160); `infer_color_mode` matches substrings like `"mono"` in free text; `csv_escape` does not neutralize spreadsheet formula prefixes (`=`, `+`, `-`, `@`).
- **Remediation:** Store explicit `page_count` and structured `color_mode` on `SpoolJob` from the prepress/PDF parser, and harden CSV export against formula injection.

### P0-14 — Silent Fallback When Configured ICC Profile Is Missing
- **Location:** `crates/keyplate-core/src/engine.rs:150-155`; `crates/keyplate-doc/src/image.rs:144`.
- **Problem:** `engine.rs` silently drops a configured ICC path via `.filter(|p| p.exists())` and falls back to uncalibrated GCR without error. `image.rs` ignores embedded RGB ICC profiles whenever `source_space != SourceSpace::Srgb`.
- **Remediation:** Fail explicitly if a user-configured ICC profile cannot be loaded, and honor valid embedded ICC profiles consistently regardless of default fallback space.

---

## 2. Confirmed High-Priority Defects (P1)

| ID | Location | Defect Summary |
| :--- | :--- | :--- |
| **P1-01** | `tauri.windows.conf.json` vs `tauri.conf.json` | `tauri.windows.conf.json` overwrites `nsis.languages` to `["Italian"]`, breaking the EN/IT installer language selector. |
| **P1-02** | `apps/keyplate-ui/src-tauri/src/lib.rs` (`.setup()`) | `unsafe { std::env::set_var("KEYPLATE_RESOURCE_DIR", ...) }` called in multithreaded runtime (Unix UB); pass path via `OnceLock`. |
| **P1-03** | `apps/keyplate-ui/src-tauri/tauri.conf.json` | `"csp": null` leaves WebView without Content Security Policy despite privileged Tauri commands. |
| **P1-04** | `crates/keyplate-color/src/icc.rs` & `preflight.rs` | Unchecked `width * height * 4` buffer math and `offset + size` ICC tag math; `CmykPolicy::Reseparate` silently falls back to pass-through when source ICC is missing; profile equality compares description strings instead of ICC Profile ID / SHA-256; TIFF CMYK check reads only first 64 KB (misses IFD at end of file). |
| **P1-05** | `crates/keyplate-doc/src/{impose,prepress,booklet,nup}.rs` | Single fixed dimension + bleed distorts aspect ratio (`impose.rs:372-379`); tonal saturation uses Rec.709 on non-linear sRGB (`prepress.rs:83`); booklet creep shifts content into fixed `rectclip` (`booklet.rs:480-486`); N-up assumes all pages match page 1 (`nup.rs:131-155`); PDFium re-opens the PDF file on every page (`pdf_render.rs:123-126`) and buffers entire multi-page PS in RAM. |
| **P1-06** | `crates/keyplate-job/src/{postscript,pjl}.rs`, `pdf.rs` | `*JCL` PPD options are silently skipped (`postscript.rs:51`); Konica Minolta PJL commands (`KMGLOSSY`, `THICK1PLUS`) hardcoded for all brands (`pdf.rs:228-251`); `\x1B` not stripped from `job_name` in `pdf.rs:198` (PJL injection risk); UTF-8 em-dash emitted in PS `StandardEncoding` (`postscript.rs:188`); `vdp.rs:529` replaces non-Latin1 chars (e.g. `€`) with `?`. |
| **P1-07** | `crates/keyplate-ppd/src/{parser,constraints}.rs` | `*OrderDependency` ignores section (`DocumentSetup`/`PageSetup`/`JCLSetup`); `<hex>` escapes not decoded in invocation code; UTF-8 PPD encoding corrupted by Latin-1 decode; `*ImageableArea` & `*PaperDimension` not extracted; case-sensitive constraint lookup; **0 unit tests** in `keyplate-ppd`. |
| **P1-08** | `apps/keyplate-spooler/src/{store,worker,auth,webhooks,mdns,hotfolder}.rs` | `update_job` omits `emit_changed()` (stale SSE clients); single serialized print worker causes head-of-line blocking across multiple printers and lacks mid-stream cancellation; Argon2 runs synchronously on Tokio threads + username timing oracle + no rate limiting + `owner_user` keyed by mutable username instead of `user_id`; webhooks lack SSRF protection & retry; mDNS regenerates UUID on every restart and sends no goodbye (`TTL=0`); Hot Folder copies before checking `max_bytes`. |
| **P1-09** | `crates/keyplate-net/src/{raw9100,ipp,discovery}.rs` | `raw9100.rs` has no write/shutdown timeout; IPP codec duplicated between client & server and lacks IPP Collections (`media-col`) and IPPS/TLS; `discovery.rs` scans only port 9100 and parses JSON via `.find()`. |
| **P1-10** | Codebase Architecture | Duplicated PS CMYK/zlib/ASCII85 emission across 5 call sites, duplicated `blit_clipped`, `KeyplateEngine` in `keyplate-core` diverged from `keyplate-ui`, empty stub files (`docs/ARCHITECTURE.md`, `quirks.rs`), heavy PNG screenshots (~14.6 MB) in Git history. |

---

## 3. Honest Competitive Matrix (Baseline `v1.1.1`)

| Capability | KeyPlate (`v1.1.1` Audit) | CUPS | SavaPage | Passermark | Fiery / Caldera | KeyPlate Strategic Advantage |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **ICC & CMYK Color Engine** | Incomplete / P0 defects (`moxcms` untested on CMYK, no BPC, flawed TAC & fallback) | Delegated to external filters / Ghostscript | None | Out of scope | Industry benchmark (DeviceLink, G7/FOGRA, Spot) | Lightweight open-source RIP validated against LittleCMS 2 with integrated Soft-Proof |
| **PDF Pipeline & Preflight** | P0 defects (sRGB raster round-trip; string-search preflight broken on `/ObjStm`) | Vector via Ghostscript / Poppler | CUPS proxy | Specialized mark/workflow tools | Industry benchmark (APPE, PDF/X-4, overprint) | Structural ISO 32000 preflight + vector PDF-to-PDF imposition without proprietary lock-in |
| **Imposition, Booklet & VDP** | Partial (grid, booklet, N-up, VDP exist; geometry/creep/duplex sign bugs) | Basic N-up | Basic web N-up | Registration/imposition focus | Advanced (Impose, JobMaster, 2D Nesting) | Unified open-source studio with live preview & mechanical duplex calibration |
| **LAN Spooler & Virtual IPP** | Working prototype with P0/P1 defects (fail-open auth, unauth IPP, URF, single worker) | UNIX standard (complex for prepress) | Strong pull-print & quotas on CUPS | Not a print server | Expensive proprietary server | **Core differentiator:** single static binary (Linux/Alpine LXC/Win/Mac) with Hold/Processed Queue, SNMP & direct PPD |
| **Accounting & Costing** | P0 defect (counts `copies`, not pages; heuristic color) | Basic `page_log` | Strong quotas & billing | Out of scope | MIS-integrated | Accurate per-page/color/project accounting with hardened CSV export |
| **Scan & SNMP Telemetry** | Solid foundation (eSCL + WSD + SNMP + Android proxy) | External (SANE) | None | Out of scope | Vendor-locked telemetry | Unified multi-vendor print, scan & consumable maintenance console |
| **Mobile & Distribution** | P0 defects (310 MB APK, lifecycle/share/updater bugs, unsigned desktop updates) | Web UI | Web App | Desktop | Proprietary companions | Native lightweight app (< 35 MB), Flatpak, SignPath & signed updates |