# Roadmap di Keyplate

[English](ROADMAP.md) · **Italiano**

Questo documento descrive le tappe di sviluppo pianificate per **Keyplate** (`v1.0` -> `v1.2`). Le priorità possono evolvere in base ai feedback della community e ai profili stampante ricevuti.

---

## v1.0.0 — Release Stabile (Completata)
- [x] Motore di prestampa CMYK/ICC (`moxcms`), Soft-Proof live, ispezione lastre singole e Heatmap TAC a 3 zone
- [x] Preflight PDF automatico, Imposizione (Step & Repeat, N-up, Opuscoli a punto metallico, VDP Cut & Stack)
- [x] Spooler LAN self-hosted (`keyplate-spooler`) con Stampante Virtuale IPP Hold Queue (`/ipp/print`), SSE, RBAC, OpenAPI 3.1 e Webhook
- [x] Acquisizione scanner di rete (eSCL / AirScan e WSD-Scan)
- [x] Telemetria SNMP live e monitoraggio manutenzione consumabili
- [x] CI multipiattaforma e artefatti Release (Windows x64/ARM64, macOS ARM64, Linux x64/musl, APK Android)

---

## v1.1 — Esperienza Mobile, Stampante Virtuale IPP Cross-OS & Catalogo Hardware
- [ ] **Android Nativo, Autorizzazioni & Condivisione**
  - [ ] Richiesta esplicita delle autorizzazioni runtime per rete LAN e notifiche
  - [ ] Intent-filter nativi `ACTION_SEND` / `ACTION_SEND_MULTIPLE` ("Condividi con Keyplate" per PDF e immagini)
  - [ ] Instradamento automatico della telemetria SNMP/discovery su `/api/proxy/snmp` su Android (risolve `os error 1` UDP)
  - [ ] Guida HTTPS per chi utilizza il Web Share Target via PWA
- [ ] **Wizard / Installer Stampante Virtuale IPP Cross-OS**
  - [ ] Rilevamento automatico OS e versione con scelta del nome stampante dalle Impostazioni o tramite script guidato
  - [ ] **Windows**: creazione automatica coda via `Add-Printer` + `Microsoft IPP Class Driver`
  - [ ] **macOS & Linux**: configurazione automatica coda CUPS via `lpadmin` (`-m everywhere`)
  - [ ] **Android & Discovery LAN**: annuncio mDNS / DNS-SD (`_ipp._tcp`, `rp=ipp/print`) dallo spooler + flusso guidato mobile
- [ ] **Notifiche Locali & Avvisi Webhook**
  - [ ] Notifiche su Desktop e Android per lavori completati, errori di stampa/SNMP e nuovi documenti arrivati in Hold Queue
- [ ] **Espansione Catalogo Stampanti (`printers/*.yaml`) & Hot Folder**
  - [ ] Nuovi profili community validati per Brother, HP LaserJet, Canon, Epson WorkForce, Ricoh IM, Xerox e Kyocera ECOSYS
  - [ ] Hot Folder associati automaticamente a preset carta e profili ICC

---

## v1.2 — Distribuzione, Firma Gratuita & Prestampa Avanzata
- [ ] **Canali di Distribuzione e Firma Open-Source**
  - [ ] **Android**: firma release stabile con keystore su GitHub Secrets + valutazione pubblicazione su F-Droid
  - [ ] **Linux**: pacchetti Flatpak (Flathub) e AppImage con permessi LAN/SNMP corretti
  - [ ] **Windows**: richiesta firma gratuita open-source tramite SignPath Foundation
  - [ ] **macOS**: distribuzione `.dmg` ottimizzata e guida rapida Gatekeeper
- [ ] **Prestampa Avanzata & Nuove Lingue**
  - [ ] Esportazione Report di Preflight in PDF (audit conformità stampa / PDF/A)
  - [ ] Strumento visivo interattivo per la calibrazione del creep del dorso negli opuscoli
  - [ ] Nuove lingue d'interfaccia (`de`, `fr`, `es`)

---

Vuoi contribuire alla prossima versione? Apri un thread su [GitHub Discussions](https://github.com/dddanydv/KeyPlate/discussions) o proponi un profilo stampante tramite i nostri [Issue Templates](https://github.com/dddanydv/KeyPlate/issues/new/choose).