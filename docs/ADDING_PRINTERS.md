# Adding a Printer Profile to Keyplate

Keyplate separates its generic PostScript / PJL / RAW 9100 / Printer-MIB engine from vendor-specific hardware details using declarative YAML files in `profiles/printers/<vendor>/<model>.yaml`.

You can add support for a new printer family **without writing Rust code**.

## 1. Check Hardware Requirements

* **TCP RAW (port 9100)** + **PostScript Level 3** (or PDF Direct)
* Manufacturer **`.ppd`** file (from the Linux or macOS PostScript driver)
* **SNMP v1/v2c** (read-only) for toner, trays, alerts and counters (RFC 3805 Printer-MIB)

## 2. Create a Profile YAML

Copy an existing profile under `profiles/printers/` (for example `profiles/printers/konica-minolta/bizhub-c224e.yaml`) into `profiles/printers/<vendor>/<model>.yaml` and adjust `id`, `vendor`, `family`, `models`, `match_patterns`, `pjl` and `snmp.counters`.

## 3. Register & Validate

1. Add the profile `include_str!` path to `BUNDLED_PROFILES` in `crates/keyplate-core/src/catalog.rs` if you want it bundled in desktop/Android builds.
2. Run the automated checks locally:

```bash
npm --prefix apps/keyplate-ui run check:printers
cargo test -p keyplate-core
```

3. Open a Pull Request describing the tested printer model and firmware.
