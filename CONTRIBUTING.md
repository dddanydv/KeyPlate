# Contributing to Keyplate

Thank you for helping make Keyplate work seamlessly across more printers and languages!

## 1. Adding a Printer Profile (`printers/*.yaml`)
You do **not** need to touch Rust or Svelte code to add support for a printer model:
1. Copy an existing profile in `printers/` (for example `printers/generic-postscript.yaml`).
2. Fill in `id`, `vendor`, `family`, `models`, `match_patterns`, `protocols` (`raw_port`, `languages`, `pdf_direct`, `scanner`) and `capabilities`.
3. Set `status: "community"` for newly submitted profiles (maintainers promote tested profiles to `verified`).
4. Validate against `printers/_schema.json`:
```bash
npm --prefix apps/keyplate-ui run check:printers
```

> **Note on PPD files:** Do not commit proprietary manufacturer `.ppd` files unless their license allows GPLv3 redistribution. Document the official driver link in `ppd.notes` or configure the printer for **IPP Everywhere (driverless)**.

## 2. Adding or Updating Translations (`locales/*.yaml`)
1. Copy `locales/en.yaml` to `locales/<lang>.yaml` and update `_meta`.
2. Keep all placeholder variables (`{count}`, `{user}`, `{dpi}`, etc.) intact.
3. Validate key parity across all locales:
```bash
npm --prefix apps/keyplate-ui run check:locales
```

## 3. Code Changes (Rust / Svelte)
Before opening a Pull Request, please run:
```bash
cargo test --workspace
cargo clippy --workspace --all-targets
npm --prefix apps/keyplate-ui run check:locales
npm --prefix apps/keyplate-ui run check:printers
npm --prefix apps/keyplate-ui run build
```