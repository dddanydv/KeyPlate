# Contributing to Keyplate

Thank you for your interest in contributing to **Keyplate**! Contributions of all kinds are welcome — code, printer YAML hardware profiles, UI translations, bug reports, and documentation. *(You are welcome to open issues and discussions in either English or Italian.)*

## Ways to Contribute

### 1. Add a Printer Hardware Profile (`printers/*.yaml`)
1. Copy an existing profile in `printers/` as a starting template.
2. Fill in paper sizes, weight limits, transport protocols (`RAW` / `IPP`), and SNMP details if verified.
3. Validate the catalog before opening a PR:
```bash
npm --prefix apps/keyplate-ui run check:printers
```

### 2. Add or Improve a Translation (`locales/*.yaml`)
1. Edit an existing locale file or create a new one in `locales/` (e.g. `de.yaml`, `fr.yaml`, `es.yaml`).
2. Validate key parity across all locales:
```bash
npm --prefix apps/keyplate-ui run check:locales
```

### 3. Code Contributions (Rust / Tauri / Svelte 5)
1. Fork the repository and create a descriptive branch (`feat/...`, `fix/...`, `docs/...`).
2. Run the full verification suite locally before pushing:
```bash
npm --prefix apps/keyplate-ui run check:locales
npm --prefix apps/keyplate-ui run check:printers
npm --prefix apps/keyplate-ui run build
cargo clippy --workspace --all-targets
cargo test --workspace
```
3. Open a Pull Request using the PR template.

## Community Standards
Please follow our [Code of Conduct](CODE_OF_CONDUCT.md) in all interactions.