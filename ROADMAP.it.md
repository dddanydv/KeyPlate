# Roadmap di KeyPlate

[English](ROADMAP.md) · **Italiano**

Questa roadmap definisce il piano ingegneristico per portare **KeyPlate** da prototipo rapido `v1.x` a piattaforma open-source di prestampa e gestione stampa matematicamente rigorosa, affidabile e manutenibile.

Le priorità seguono un ordine stretto di criticità ingegneristica (**P0 → P3**) derivato dall'audit completo del codice ([`AUDIT.md`](AUDIT.md)). Nessuna funzionalità è considerata chiusa finché i suoi invarianti matematici/di protocollo e i test automatici non passano in CI.

---

## Storico & Baseline

### v1.0.0 — Prototipo Iniziale (Completata)
- [x] Pipeline iniziale CMYK/ICC (`moxcms`), Soft-Proof live, vista lastre singole e Heatmap TAC
- [x] Prototipi di imposizione Step & Repeat, N-up, Opuscoli a punto metallico e VDP Cut & Stack
- [x] Spooler LAN standalone (`keyplate-spooler`) con Stampante Virtuale IPP Hold Queue, SSE, RBAC, OpenAPI 3.1 e Webhook
- [x] Acquisizione scanner di rete (eSCL / AirScan e WSD-Scan) e telemetria SNMP live
- [x] CI multipiattaforma (Windows x64/ARM64, macOS ARM64, Linux x64/musl, APK Android)

### v1.1.x — UI di Precisione, Onboarding & Validazione sul Campo (Completata con Regressioni Note)
- [x] Drawer mobile con swipe, profili Base vs Esperto, `WelcomeWizard` animato, ampolle toner e console Manutenzione
- [x] Wizard cross-OS Stampante Virtuale IPP + responder mDNS/DNS-SD
- [x] Catalogo hardware YAML ampliato (15 profili multi-marca)
- [x] Infrastruttura prototipale di auto-update (Desktop, Android, AppImage Linux e Spooler)
- [!] **Esiti di campo e audit:** i test su `v1.1.1` hanno fatto emergere difetti P0 critici (APK Android non strippato da 310 MB, gestione fragile di permessi/condivisione/standby su Android, TLS mancante sui crate client/rete, auth fail-open e problemi IPP/URF sullo spooler, oltre a difetti matematici e sulla pipeline PDF). Tutti vengono risolti alla radice nelle fasi seguenti.

---

## Fase 0 — Audit Tecnico, Matematico e Architetturale Completo (Completata)
- [x] Audit linea-per-linea in sola lettura di packaging, `keyplate-color`, `keyplate-doc`, `keyplate-job`, `keyplate-ppd`, `keyplate-net`, `keyplate-core` e `keyplate-spooler`
- [x] Pubblicazione di [`AUDIT.md`](AUDIT.md) con riferimenti file/riga, scenari di fallimento, rimedi teorici e matrice competitiva onesta (vs CUPS, SavaPage, Passermark, Fiery, Caldera)
- [x] Ristrutturazione di `ROADMAP.md` e `ROADMAP.it.md` dando precedenza a stabilità P0, firme/distribuzione e rigore matematico prima delle nuove feature

---

## v1.2.0 — Hardening Piattaforma, Aggiornamenti Firmati & Distribuzione Open (P0)
*Obiettivo: eliminare in modo definitivo tutti i problemi bloccanti su Android, Desktop e Spooler, anticipando firme e canali di distribuzione affidabili.*

### 1. Igiene Build, Sicurezza & TLS Ovunque
- [ ] Configurazione `[profile.release]` nel workspace (`strip = "symbols"`, `lto = "thin"`, `codegen-units = 1`) e sostituzione di `tokio` `"full"` con le sole feature necessarie
- [ ] Abilitazione TLS per piattaforma (`rustls-tls` su Linux/Android, `native-tls` su Windows/macOS) su `keyplate-spooler`, `keyplate-net`, `keyplate-scan` e `keyplate-ui`
- [ ] Rimozione di `unsafe { std::env::set_var(...) }` in `src-tauri/src/lib.rs` (iniezione thread-safe via `OnceLock`)
- [ ] Attivazione Content Security Policy (CSP) restrittiva in `tauri.conf.json` e correzione del conflitto `nsis.languages` in `tauri.windows.conf.json` (ripristino selettore lingua EN/IT)
- [ ] Pulizia repository (rimozione file stub vuoti / residui di runtime, ottimizzazione screenshot pesanti)

### 2. Plugin Android Nativo & Ciclo di Vita
- [ ] Riduzione APK Android da **310 MB a < 40 MB** (verificata con gate automatico in CI)
- [ ] Sostituzione di `scripts/android-patch.py` (`FileObserver`, file JSON ponte, `Process.killProcess()`) con un **plugin Tauri Android nativo** (Kotlin `@TauriPlugin` / JNI)
- [ ] Permessi runtime puliti (`NEARBY_WIFI_DEVICES`, `POST_NOTIFICATIONS`) con canale notifiche dedicato e zero uccisione del processo
- [ ] Fix standby / ciclo di vita Activity (nessun riavvio da zero tornando alla Home o cambiando app)
- [ ] Fix condivisione nativa `ACTION_SEND` / `ACTION_SEND_MULTIPLE` / `ACTION_VIEW` da Galleria, File e lettori PDF
- [ ] Aggiornamento APK in-app affidabile via `PackageInstaller` + controllo `canRequestPackageInstalls()`, `versionCode` strettamente crescente e firma release verificata

### 3. Sicurezza & Stabilità P0 dello Spooler
- [ ] Fix vulnerabilità *fail-open* su `users.json` / `index.json` corrotti (*fail-closed* + backup `.bak` + `fsync` + permessi `0600` su Unix)
- [ ] Streaming diretto su disco degli upload IPP (eliminazione del doppio buffering da 1 GB in RAM e dell'I/O bloccante su Tokio)
- [ ] Policy di autenticazione/isolamento su `/ipp/print` e risoluzione incoerenza `image/urf` tra mDNS e server IPP
- [ ] Rafforzamento self-update Spooler con verifica SHA-256, smoke test HTTPS in CI e aggiornamento sincronizzato opzionale della Web UI (`ui-dist`)

### 4. Aggiornamenti Firmati & Canali di Distribuzione
- [ ] **Auto-Update Desktop:** migrazione a `tauri-plugin-updater` con verifica firma crittografica `minisign` e manifest `latest.json` su Windows, macOS e Linux
- [ ] **Firma Windows:** richiesta e integrazione firma open-source gratuita tramite **SignPath Foundation**
- [ ] **Packaging Linux:** rilascio **Flatpak** (manifest pronto per Flathub con permessi LAN/SNMP/mDNS espliciti) e **AppImage** firmato
- [ ] **Distribuzione Open Android:** APK release firmato + metadati compatibili con repo **F-Droid / IzzyOnDroid** e **Obtainium** *(nota: l'ingresso in F-Droid Main richiede la rimozione dei binari PDFium precompilati — pianificato in v2.0)*

**Criteri di Accettazione & Test:** gate CI su APK `< 40 MB`, `apksigner verify` e upgrade `N -> N+1` senza disinstallare su Android, Windows, Linux e Spooler Alpine LXC; test HTTPS in CI su tutti i target; test *fail-closed* su JSON corrotti.

---

## v1.3.0 — Rigore Matematico, Colorimetria & Motore Grafico (P0 / P1)
*Obiettivo: rendere ogni conversione colore, controllo preflight PDF e trasformazione geometrica matematicamente fondata, documentata e dimostrata da test.*

### 1. Color Management Validato (`keyplate-color`)
- [ ] Validazione trasformazioni RGB→CMYK, CMYK→CMYK e CMYK→sRGB contro vettori di riferimento **LittleCMS 2** (patch FOGRA39/CGATS) con limiti `ΔE00` dichiarati
- [ ] Implementazione Black Point Compensation (BPC) su Relative Colorimetric (verifica parità `moxcms` o integrazione `lcms2` dove richiesto dalla fedeltà prestampa)
- [ ] Conversione scala di grigi e ritocchi tonali in **RGB lineare (EOTF sRGB)** con mappatura su curva tonale di stampa
- [ ] Sostituzione dell'override discontinuo `r == g && g == b` con preservazione nero/grigio mirata a oggetti testo/vettoriali o blending continuo `C^1` in funzione della croma `C*_ab`
- [ ] Redesign limitatore TAC: rispetto del TAC nativo del profilo ICC; riduzione TAC forzata tramite ICC/DeviceLink CMYK→CMYK o scambio GCR vincolato con arrotondamento a somma controllata
- [ ] Rimozione dicitura fuorviante `"GCR calibrato"` dal fallback non profilato; compositing alpha su bianco carta `(255, 255, 255)`; passaggio diretto dei file CMYK nativi via `convert_cmyk_to_cmyk`; errore esplicito se un profilo ICC configurato manca
- [ ] Confronto profili tramite **ICC Profile ID / SHA-256**; aritmetica `checked` anti-overflow; lettura TIFF IFD su intero file

### 2. Motore PDF Strutturale & Geometria (`keyplate-doc` & `keyplate-job`)
- [ ] Sostituzione del preflight testuale (`pdf.rs`) con parser strutturale **ISO 32000** (`xref`, `/ObjStm`, `/Pages`, `/Resources`, `/OutputIntents`, font embedding, trasparenze e box fisiche `MediaBox`/`TrimBox`/`BleedBox`/`CropBox` in virgola mobile)
- [ ] Introduzione pipeline **vettoriale PDF-to-PDF** (Form XObject) per imposizione, crocini, bleed e VDP senza rasterizzazione distruttiva via sRGB; valutazione rasterizzazione CMYK nativa (backend opzionale Ghostscript/MuPDF) e rimozione dei tetti silenziosi `7200`/`4800 px`
- [ ] Fix bug geometrico `auto_bleed` + `ActualSize` (`image.rs`, `pdf_render.rs`), distorsione proporzioni su misura singola fissa (`impose.rs`) e clipping del creep (`booklet.rs`)
- [ ] Correzione convenzione di segno del Target Calibrazione Fronte/Retro (`calibration.rs`) per ribaltamento `LongEdge` e `ShortEdge`
- [ ] Apertura singola del PDF per job (non per pagina), emissione PostScript in streaming senza accumulo RAM, eliminazione duplicazione codice PS/blit, protezione anti-PJL injection (`\x1B`) e isolamento comandi PJL proprietari per marca

### 3. Suite di Verifica Scientifica
- [ ] Test numerici di riferimento colorimetrico (`ΔE00` vs LittleCMS 2) e funzioni di trasferimento lineari/gamma
- [ ] Property-based testing (`proptest`) su geometria imposizione, bleed, segnature opuscoli e trasformazioni F/R
- [ ] Fuzzing (`cargo-fuzz`) sui parser ICC, PDF, PPD e frame binari IPP
- [ ] Golden-image test deterministici in CI su corpus di PDF e immagini reali

**Criteri di Accettazione & Test:** zero difetti P0/P1 aperti su `keyplate-color` e `keyplate-doc`; patch di riferimento entro soglie `ΔE00` dichiarate; corpus PDF 1.5+ `/ObjStm` superato dal preflight strutturale; golden-image test verdi in CI.

---

## v1.4.0 — Spooler di Produzione, Conformità Standard & OpenPrinting PPD (P1)
*Obiettivo: far scalare `keyplate-spooler` su ambienti multi-stampante/multi-utente e completare la conformità PPD/IPP/SNMP.*

### 1. PPD Completo & OpenPrinting On-Demand
- [ ] Completamento parser `keyplate-ppd`: `*OrderDependency` per sezione (`JCLSetup`/`DocumentSetup`/`PageSetup`), decodifica `<hex>` nei codici JCL/PS, gestione `*LanguageEncoding` UTF-8, estrazione `*ImageableArea`/`*PaperDimension`, emissione `*JCL` in `keyplate-job`, vincoli completi con test unitari e fuzzing
- [ ] **OpenPrinting PPD On-Demand:** ricerca e download del singolo `.ppd` direttamente dalle Impostazioni (6.700+ modelli validati, `0 KB` nell'installer)
- [ ] **Sync Configurazione Spooler:** sincronizzazione profili stampanti, ICC e preset carta dallo Spooler verso client Desktop e Android

### 2. Concorrenza Multi-Stampante, Conformità IPP & Hardening Sicurezza
- [ ] Pool di worker concorrenti per stampante (zero *head-of-line blocking*) con cancellazione job in volo (`CancellationToken`) e backend IPP/IPPS in uscita oltre a Raw 9100 (con timeout di scrittura/chiusura)
- [ ] Codec IPP unificato (`keyplate-net` + `keyplate-spooler`) con supporto RFC 8010/8011 Collection (`media-col`), `queued-job-count`/`job-state-reasons` accurati e persistenza job IPP
- [ ] Fix `emit_changed()` mancante in `SpoolStore::update_job` per aggiornamenti SSE real-time; UUID mDNS persistente tra riavvii + pacchetto goodbye (`TTL=0`) allo spegnimento
- [ ] Hardening auth & webhook: Argon2 su `spawn_blocking`, rimozione timing oracle al login, rate limiting, proprietà job/accounting legata a `user_id` immutabile, filtro anti-SSRF e retry esponenziale sui webhook
- [ ] Fix accuratezza Accounting (conteggio pagine reali, modalità colore strutturata e protezione CSV Formula Injection)
- [ ] Audit di `crates/keyplate-net/src/snmp.rs`, `crates/keyplate-scan/*` e allineamento di `keyplate-core::KeyplateEngine` con `keyplate-ui`

**Criteri di Accettazione & Test:** test di integrazione concorrenti multi-stampante (stampante A bloccata non ferma stampante B); test conformità IPP RFC 8010/8011 (`media-col`); suite unit + fuzz su `keyplate-ppd`; accounting verificato su PDF multipagina.

---

## v1.5.0 — Suite Prestampa Completa ("Anti-Fiery") (P2)
*Obiettivo: offrire le funzionalità prestampa complete costruite sopra le fondamenta validate di v1.2—v1.4.*

- [ ] **Tinte Piatte & Separazioni:** rilevamento tinte spot `/Separation` e `/DeviceN` (Pantone/custom), mappatura Lab→CMYK e anteprima simulata Overprint / Knockout nel Soft-Proof Studio
- [ ] **Calibrazione Media & Linearizzazione:** curve TVI / linearizzazione per tipo di carta e importazione misure spettrofotometro CGATS (es. ArgyllCMS)
- [ ] **Hot Folder di Produzione & Costi:** Hot Folder con Job Ticket completi (carta + ICC + imposizione), rilevamento stabilità file robusto, archivio ristampe e stima costo copia in Accounting
- [ ] **Report Preflight & PDF Print-Ready:** esportazione Report di Preflight PDF/HTML (audit conformità PDF/X-1a / PDF/X-4) ed export PDF pronto stampa con box, bleed e OutputIntent coerenti
- [ ] **Imposizione Avanzata & Calibratore Spine-Creep:** calibratore visivo spine-creep basato sullo spessore carta (caliper), segnature multiple, scale colore/segni di registro e VDP da CSV con barcode/QR vettoriali
- [ ] **Localizzazione:** aggiunta lingue tedesco (`de`), francese (`fr`) e spagnolo (`es`) validate da `check:locales`

**Criteri di Accettazione & Test:** validazione su corpus di PDF reali con tinte piatte, sovrastampa, segnature e trasparenze; precisione geometrica verificata a `±0,1 mm`; zero chiavi locale mancanti in CI.

---

## v2.0.0 — Ottimizzazione Misurata, Grande Formato & F-Droid Main (P3)
*Obiettivo: ottimizzazioni guidate da benchmark, motore grande formato su bobina e piena idoneità F-Droid Main.*

- [ ] **Performance & GPU Misurata:** benchmark riproducibili (`criterion`) su rasterizzazione, separazione ICC e soft-proof; valutazione accelerazione GPU (`wgpu`) **solo** dove i benchmark dimostrano un guadagno reale senza sacrificare il determinismo colorimetrico
- [ ] **Gestione Bobine & Nesting 2D ("Anti-Caldera" Open):** catalogo bobine 24"—64" con calcolo area (`m²`) e scarti, nesting 2D automatico, pannellizzazione/tiling con sormonti, bleed ed etichette di montaggio, segni occhielli/asole
- [ ] **Plotter a Protocolli Aperti & Ponte CutContour:** stampa diretta su plotter a protocolli aperti (PDF, PostScript, IPP, HP-GL/2) ed export PDF su bobina preservando tracciati vettoriali `CutContour`
- [ ] **Idoneità F-Droid Main:** rimozione dei binari `.so` precompilati dalla build Android (renderer compilato 100% da sorgente / backend Android `PdfRenderer`) per soddisfare le policy F-Droid
- [ ] **Documentazione & API Stabile v2:** completamento di `docs/ARCHITECTURE.md`, specifiche matematiche e contratto OpenAPI v2 dello Spooler

**Criteri di Accettazione & Test:** report `criterion` prima/dopo ogni ottimizzazione; zero regressioni sui test golden-image e colorimetrici; build Android riproducibile da sorgente.

---

Vuoi contribuire? Consulta [`AUDIT.md`](AUDIT.md), apri una discussione su [GitHub Discussions](https://github.com/dddanydv/KeyPlate/discussions) o segnala PDF/PPD di test tramite [Issues](https://github.com/dddanydv/KeyPlate/issues/new/choose).