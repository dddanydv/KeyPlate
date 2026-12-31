# Keyplate

> [English](README.md) · **Italiano**

**Studio di prestampa open-source, Soft-Proofing ICC/CMYK, controllo PPD e server di stampa di rete.**

Keyplate è un'applicazione desktop multipiattaforma (Tauri 2 + Rust + Svelte 5) abbinata a uno spooler di rete self-hosted leggero (`keyplate-spooler`). Nasce per studi grafici, copisterie e operatori esigenti che vogliono stampe PostScript/PDF deterministiche, separazione colore ICC accurata e una coda condivisa moderna senza vincoli proprietari.

---

## Funzionalità Principali

### Prestampa e Motore Colore
- **Separazione CMYK ICC reale (`moxcms`)**: da sRGB / Display P3 / profili incorporati verso FOGRA39, FOGRA29 o qualsiasi profilo ICC CMYK di sistema, con Rendering Intent, conservazione Nero Puro (solo K) e grigi neutri.
- **Soft-Proof Studio live**: ispezione lastre singole (`C`, `M`, `Y`, `K`), **Heatmap TAC termica a 3 zone** (ambra / rosso / magenta critico) con slider soglia live e **Guida TAC** integrata.
- **Preflight PDF automatico**: controlla `MediaBox` / `TrimBox` / `BleedBox` (abbondanza reale in mm), font non incorporati, trasparenze, tinte piatte/Pantone, tag PDF/X e spazi colore RGB/CMYK.
- **Imposizione e Finitura**: griglie Step & Repeat, N-up, **Opuscoli** a punto metallico con creep dorso, **Auto-Bleed** a specchio, crocini vettoriali PostScript 3 in solo nero K, **numerazione progressiva VDP (Cut & Stack)** con linea di perforazione e taratura meccanica del registro fronte/retro.
- **Standard Carta ISO e ANSI/US**: `A4`, `A3`, `SRA3`, `A5`, `Letter`, `Legal`, `Tabloid (11x17")`, `Super B (13x19")`, `Statement` e formati personalizzati.

### Stampanti, Protocolli e Scansione
- **Doppio protocollo di invio**: **TCP RAW 9100** industriale (PostScript Level 3 + PJL PDF Direct + parser PPD completo con validazione `*UIConstraints`) e **IPP Everywhere / AirPrint** driverless (nessun file PPD richiesto).
- **Catalogo Hardware YAML modulare (`printers/*.yaml`)**: separa specifiche, limiti carta e quirk della stampante dal codice sorgente.
- **Scanner di rete**: supporto sia **eSCL / AirScan** sia **WSD-Scan (DPWS)** con fusione PDF multipagina senza ricompressione, rotazione e riordino pagine.
- **Telemetria SNMP in tempo reale**: livelli toner CMYK, usura tamburi/fusore, cassetti, contatori e avvisi hardware.

### Spooler di Rete (`keyplate-spooler`)
- **Modalità Standalone o Spooler LAN**: stampa diretta da desktop oppure coda condivisa tra Windows, macOS, Linux, iPad e smartphone.
- **Stampante Virtuale IPP (`/ipp/print`)**: stampa da Windows, macOS, Linux o Android direttamente nella **Hold Queue** di Keyplate per ispezionare il lavoro prima di inviarlo su carta.
- **Multiutente & RBAC**: password cifrate con Argon2id, richieste di accesso (`pending` -> approvazione Admin), gestione ruoli (`Admin`, `Operator`, `Submitter`, `Viewer`), foto profilo e recupero password Admin via CLI (`--reset-password`).
- **Real-Time SSE, Hot Folder, Condivisione Android PWA (`/share-target`), Contabilità CSV, OpenAPI 3.1 (`/api/openapi.json`) e Webhook HMAC-SHA256**.

---

## Avvio Rapido

### Sviluppo Desktop
```bash
# Test e analisi statica sull'intero workspace Rust
cargo test --workspace
cargo clippy --workspace --all-targets

# Avvio dell'app desktop Tauri
npm --prefix apps/keyplate-ui install
npm --prefix apps/keyplate-ui run tauri dev
```

### Spooler Self-Hosted (Linux / Proxmox / Docker)
```bash
# Compila l'interfaccia web statica (servita direttamente dallo spooler)
npm --prefix apps/keyplate-ui run build

# Avvia lo spooler
keyplate-spooler \
  --bind 0.0.0.0:8740 \
  --data-dir /var/lib/keyplate-spooler \
  --ui-dir /var/lib/keyplate-spooler/ui-dist
```

- Endpoint Stampante Virtuale IPP (Hold Queue): `http://<IP-SERVER>:8740/ipp/print`
- Specifica OpenAPI 3.1: `http://<IP-SERVER>:8740/api/openapi.json`

### Recupero Emergenza Password Admin
```bash
keyplate-spooler \
  --data-dir /var/lib/keyplate-spooler \
  --reset-password admin \
  --new-password NuovaPasswordSicura
```

---

## Contribuire e Licenza

I contributi — in particolare nuovi profili stampante YAML (`printers/`) e traduzioni (`locales/`) — sono benvenuti! Consulta [CONTRIBUTING.md](CONTRIBUTING.md).

Rilasciato sotto licenza **GNU General Public License v3.0 (GPLv3)**.