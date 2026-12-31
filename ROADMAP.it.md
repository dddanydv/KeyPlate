# Roadmap di Keyplate

[English](ROADMAP.md) · **Italiano**

Questo documento descrive le tappe di sviluppo pianificate per **Keyplate** (`v1.0` -> `v2.0`). Le priorità possono evolvere in base ai test reali in tipografia e ai feedback della community.

---

## v1.0.0 — Release Base (Completata)
- [x] Motore di prestampa CMYK/ICC (`moxcms`), Soft-Proof live, ispezione lastre singole e Heatmap TAC a 3 zone
- [x] Preflight PDF automatico, Imposizione (Step & Repeat, N-up, Opuscoli a punto metallico, VDP Cut & Stack)
- [x] Spooler LAN self-hosted (`keyplate-spooler`) con Stampante Virtuale IPP Hold Queue (`/ipp/print`), SSE, RBAC, OpenAPI 3.1 e Webhook
- [x] Acquisizione scanner di rete (eSCL / AirScan e WSD-Scan)
- [x] Telemetria SNMP live e monitoraggio manutenzione consumabili
- [x] CI multipiattaforma e artefatti Release (Windows x64/ARM64, macOS ARM64, Linux x64/musl, APK Android)

---

## v1.1 — Usabilità, Onboarding & Esperienza Mobile (Completata)
- [x] **Step 1 — Ergonomia Mobile & Swipe Drawer**
  - [x] Gesture swipe fluida da sinistra a destra per aprire/chiudere il menu laterale seguendo il dito
  - [x] Supporto safe-area (`100dvh`, notch e barra gesture), tap target comodi e blocco scroll sfondo a menu aperto
- [x] **Step 2 — Setup Wizard Personalizzato & Profilo Base / Esperto**
  - [x] Wizard guidato al primo avvio (lingua, profilo d'uso, modalità Standalone vs LAN Spooler, scansione stampanti LAN)
  - [x] Profilo UI globale **Base** (ufficio/stampa rapida: nasconde lastre CMYK, TAC, VDP, imposizione avanzata e settaggi raw) vs **Esperto** (studio prestampa completo), commutabile in ogni momento e collegabile ai ruoli RBAC
- [x] **Step 2b — UI di Precisione, Ampolle Toner & Nuova Manutenzione**
  - [x] Superfici studio neutre ad alto contrasto con riga di registro CMYK da 2px e icone coerenti nella sidebar
  - [x] Ampolle toner in vetro con liquido animato GPU senza sfarfallio e colonna cassetti allineata in Dashboard
  - [x] Console Manutenzione di precisione con indicatori radiali, righelli calibrati e barra Priorità Interventi
- [x] **Step 3 — Android Nativo & Condivisione**
  - [x] Richiesta esplicita delle autorizzazioni runtime per rete LAN (`NEARBY_WIFI_DEVICES`) e notifiche (`POST_NOTIFICATIONS`) + Adaptive Icons con safe zone al 62%
  - [x] Intent-filter nativi `ACTION_SEND` / `ACTION_SEND_MULTIPLE` / `ACTION_VIEW` ("Condividi con Keyplate" per PDF e immagini con copia sicura da `content://`)
  - [x] Instradamento automatico di telemetria SNMP e scansione LAN su `/api/proxy/snmp` e `/api/proxy/discover` su Android (risolve `os error 1`)
  - [x] Note HTTPS per chi utilizza il Web Share Target via PWA nelle Impostazioni
- [x] **Step 4 — Wizard Stampante Virtuale IPP Cross-OS**
  - [x] Rilevamento automatico OS con nome coda personalizzabile in Impostazioni + script standalone (`scripts/install-virtual-ipp.ps1`, `scripts/install-virtual-ipp.sh`)
  - [x] **Windows**: creazione automatica 1-clic via `Add-Printer` + `Microsoft IPP Class Driver` (con fallback `-IppURL` per Windows 11)
  - [x] **macOS & Linux**: configurazione automatica CUPS driverless via `lpadmin -m everywhere`
  - [x] **Android & Discovery LAN**: responder mDNS / DNS-SD RFC 6762/6763 (`_ipp._tcp`, `_universal._sub._ipp._tcp`, `rp=ipp/print`) integrato in `keyplate-spooler` + guida mobile
- [x] **Step 4b — Installer Desktop Personalizzato & Setup Animato**
  - [x] Installer Windows NSIS brandizzato Keyplate (`nsis-sidebar.bmp`, `nsis-header.bmp`, selettore lingua EN/IT, installazione utente/macchina, LZMA) e layout DMG curato su macOS
  - [x] Setup iniziale desktop animato a due colonne (`WelcomeWizard`) con anteprima UI live Base vs Esperto, topologia di rete animata e installazione Stampante Virtuale IPP integrata
- [x] **Step 5 — Notifiche Locali & Catalogo Stampanti**
  - [x] Notifiche locali native su Desktop e Android (`tauri-plugin-notification` + fallback Web) per job completati, errori stampa/SNMP e nuovi documenti in Hold Queue, configurabili nelle Impostazioni
  - [x] Catalogo hardware community YAML ampliato (15 profili: Brother, HP LaserJet Pro & Enterprise, Canon i-SENSYS & imageRUNNER, Epson WorkForce Enterprise, Konica Minolta bizhub, Kyocera ECOSYS & TASKalfa, Ricoh IM, Xerox VersaLink & AltaLink)

---

## v1.2 — RIP di Produzione ("Anti-Fiery") & Distribuzione Gratuita
- [ ] **Tinte Piatte & Calibrazione Colore**
  - [ ] Rilevamento e mappatura tinte piatte / Pantone (Lab -> CMYK) con anteprima sovrastampa
  - [ ] Curve di linearizzazione per supporto/macchina e importazione misure CGATS (es. ArgyllCMS)
- [ ] **Workflow Produzione & Strumenti Prestampa**
  - [ ] Hot Folder con job ticket completi (preset carta + ICC + imposizione) e archivio ristampe
  - [ ] Esportazione Report di Preflight in PDF (audit conformità stampa / PDF/A)
  - [ ] Strumento visivo interattivo per la calibrazione del creep del dorso negli opuscoli
- [ ] **Distribuzione Open & Nuove Lingue**
  - [ ] **Android**: firma release stabile con keystore su GitHub Secrets + valutazione pubblicazione su F-Droid
  - [ ] **Linux**: pacchetti Flatpak (Flathub) e AppImage con permessi LAN/SNMP corretti
  - [ ] **Windows**: richiesta firma open-source gratuita tramite SignPath Foundation
  - [ ] Nuove lingue d'interfaccia (`de`, `fr`, `es`)

---

## v2.0 — Grande Formato & Motore Bobina ("Anti-Caldera" Open)
- [ ] **Gestione Bobine & Nesting 2D (Rust)**
  - [ ] Catalogo rotoli (24"-64") con stima live di metri quadri (m²) e scarti
  - [ ] Nesting 2D automatico per ottimizzare la disposizione su bobina e ridurre gli sprechi
  - [ ] Tiling / pannellizzazione con sormonti configurabili, abbondanze ed etichette di montaggio
  - [ ] Segni automatici per occhielli e asole su striscioni e banner
- [ ] **Plotter a Protocolli Aperti & Ponte CutContour**
  - [ ] Stampa diretta su plotter con protocolli aperti PDF, PostScript, IPP o HP-GL/2 (es. HP DesignJet, Canon imagePROGRAF, Epson SureColor serie T)
  - [ ] Export PDF impaginato su bobina preservando i tracciati vettoriali `CutContour` per alimentare anche i mini-RIP proprietari gratuiti (es. VersaWorks, RasterLink)

---

Vuoi contribuire alle prossime versioni? Apri un thread su [GitHub Discussions](https://github.com/dddanydv/KeyPlate/discussions) o proponi un profilo stampante tramite i nostri [Issue Templates](https://github.com/dddanydv/KeyPlate/issues/new/choose).