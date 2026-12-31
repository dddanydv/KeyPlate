<p align="center">
  <img src="apps/keyplate-ui/src-tauri/icons/128x128@2x.png" alt="Keyplate Logo" width="100" height="100">
</p>

<h1 align="center">Keyplate</h1>

<p align="center">
  <strong>Studio di prestampa open-source, Soft-Proofing ICC/CMYK, controllo PPD e server di stampa di rete.</strong>
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>Italiano</strong> · <a href="ROADMAP.it.md">Roadmap</a> · <a href="https://github.com/dddanydv/KeyPlate/discussions">Discussions</a> · <a href="https://discord.gg/YOUR_INVITE_CODE">Discord</a>
</p>

<p align="center">
  <img src="https://img.shields.io/github/actions/workflow/status/dddanydv/KeyPlate/ci.yml?branch=main&label=CI&style=flat-square" alt="CI Status">
  <img src="https://img.shields.io/github/v/release/dddanydv/KeyPlate?label=Ultima%20Release&style=flat-square&color=success" alt="Ultima Release">
  <img src="https://img.shields.io/github/license/dddanydv/KeyPlate?style=flat-square&color=blue" alt="Licenza">
  <img src="https://img.shields.io/badge/Rust-2024-orange?style=flat-square" alt="Rust">
  <img src="https://img.shields.io/badge/Tauri-v2-blueviolet?style=flat-square" alt="Tauri">
  <img src="https://img.shields.io/badge/Svelte-v5-ff3e00?style=flat-square" alt="Svelte 5">
</p>

---

Keyplate è uno studio multipiattaforma per la prestampa e un server di stampa di rete sviluppato con **Tauri 2**, **Rust** e **Svelte 5**, abbinato a uno spooler LAN self-hosted leggero (`keyplate-spooler`). Nasce per tipografie, studi grafici e operatori che vogliono stampe PostScript/PDF deterministiche, separazione colore ICC accurata e gestione condivisa della coda senza vincoli proprietari.

## Schermate

<p align="center">
  <img src="docs/screenshots/dashboard.png" width="100%" alt="Keyplate Dashboard & Job Center">
</p>

| Soft-Proof & Studio Prestampa | Telemetria SNMP & Manutenzione |
|:---:|:---:|
| <img src="docs/screenshots/prepress-softproof.png" width="100%" alt="Soft-Proof Prestampa"> | <img src="docs/screenshots/maintenance.png" width="100%" alt="Manutenzione & Unità"> |
| **Scanner di Rete (eSCL & WSD)** | **Controllo Stampanti & Protocolli** |
| <img src="docs/screenshots/scan.png" width="100%" alt="Scanner di Rete"> | <img src="docs/screenshots/settings-ipp.png" width="100%" alt="Impostazioni & Protocolli"> |

---

## Funzionalità Principali

### Prestampa e Motore Colore
- **Separazione CMYK ICC reale (`moxcms`)**: da sRGB / Display P3 / profili incorporati verso FOGRA39, FOGRA29 o qualsiasi profilo ICC CMYK di sistema, con Rendering Intent, Nero Puro (solo K) e preservazione dei grigi neutri.
- **Soft-Proof Studio live**: ispezione lastre singole (`C`, `M`, `Y`, `K`), **Heatmap TAC termica a 3 zone** (ambra / rosso / magenta critico) con slider soglia live e Guida TAC integrata.
- **Preflight PDF automatico**: controlla `MediaBox` / `TrimBox` / `BleedBox` (abbondanza reale in mm), font non incorporati, trasparenze, tinte piatte, tag PDF/X e spazi colore RGB/CMYK.
- **Imposizione e Finitura**: Step & Repeat, N-up, Opuscoli a punto metallico con creep dorso, Auto-Bleed a specchio, crocini vettoriali PostScript 3 in solo nero K, **numerazione progressiva VDP (Cut & Stack)** con linea di perforazione e taratura del registro fronte/retro.
- **Standard Carta ISO e ANSI/US**: `A4`, `A3`, `SRA3`, `A5`, `Letter`, `Legal`, `Tabloid (11x17")`, `Super B (13x19")`, `Statement` e formati personalizzati.

### Spooler di Rete & Stampante Virtuale IPP
- **Modalità Standalone o Spooler LAN**: stampa diretta da desktop oppure coda condivisa tra postazioni desktop, tablet e smartphone.
- **Stampante Virtuale IPP (`/ipp/print`)**: stampa da Windows, macOS o Linux direttamente nella **Hold Queue** di Keyplate per ispezionare il lavoro prima di inviarlo su carta.
- **Telemetria SNMP in tempo reale**: livelli toner CMYK, tamburi OPC, developer, fusore/cinghia, cassetti, contatori e avvisi hardware.
- **Multiutente & RBAC**: autenticazione Argon2id, richieste di accesso, foto profilo e recupero password Admin via CLI.
- **Integrazioni**: SSE in tempo reale, Hot Folder, Contabilità CSV, OpenAPI 3.1 (`/api/openapi.json`) e Webhook HMAC-SHA256.

### Scanner di Rete
- **eSCL (AirScan) & WSD-Scan (DPWS)**: acquisizione da vetro o ADF direttamente in PDF multipagina senza ricompressione, con rotazione e riordino pagine.

---

## Avvio Rapido

### Scarica gli Eseguibili Desktop e Mobile
Scarica l'ultima versione da [GitHub Releases](https://github.com/dddanydv/KeyPlate/releases):
- **Windows**: `Keyplate_1.0.0_x64-setup.exe` / `.msi` (o `arm64`)
- **macOS**: `Keyplate_1.0.0_aarch64.dmg`
- **Linux**: `.AppImage` / `.rpm`
- **Android**: `Keyplate-android-arm64.apk`

> **Note sui Binari non Firmati:**
> - **Windows**: clicca su *Ulteriori informazioni* -> *Esegui comunque* se compare Windows SmartScreen.
> - **macOS**: se segnala uno sviluppatore non identificato, esegui `xattr -cr /Applications/Keyplate.app`.

### Spooler Self-Hosted (Linux / Proxmox)
Scarica `keyplate-spooler-linux-x64-musl` dagli asset della release e avvia:
```bash
# Compila l'interfaccia web statica (servita direttamente dallo spooler)
npm --prefix apps/keyplate-ui run build

# Avvia lo spooler sulla porta LAN 8740
./keyplate-spooler \
  --bind 0.0.0.0:8740 \
  --data-dir /var/lib/keyplate-spooler \
  --ui-dir /var/lib/keyplate-spooler/ui-dist
```

- **Stampante Virtuale IPP (Hold Queue)**: `http://<IP-SERVER>:8740/ipp/print`
- **Specifica OpenAPI 3.1**: `http://<IP-SERVER>:8740/api/openapi.json`
- **Reset Password Emergenza**: `./keyplate-spooler --data-dir /var/lib/keyplate-spooler --reset-password admin --new-password NuovaPasswordSicura`

---

## Roadmap e Community

- Piano di sviluppo completo: **[ROADMAP.it.md](ROADMAP.it.md)** (*[English version](ROADMAP.md)*)
- Domande e idee: **[GitHub Discussions](https://github.com/dddanydv/KeyPlate/discussions)** o **[Discord](https://discord.gg/YOUR_INVITE_CODE)**
- Vuoi aggiungere un profilo stampante YAML o una traduzione? Leggi **[CONTRIBUTING.md](CONTRIBUTING.md)**.
- Segnalazioni di sicurezza: consulta **[SECURITY.md](SECURITY.md)**.

Rilasciato sotto licenza **GNU General Public License v3.0 (GPLv3)**.