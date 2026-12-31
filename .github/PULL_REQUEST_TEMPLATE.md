## Summary
Describe what this PR changes and why.

Closes #(issue number, if applicable)

## Type of Change
- [ ] Bug fix
- [ ] New feature
- [ ] Printer YAML profile (`printers/`)
- [ ] Translation / Locale (`locales/`)
- [ ] Documentation / CI

## Verification Checklist
- [ ] `npm --prefix apps/keyplate-ui run check:locales` passes
- [ ] `npm --prefix apps/keyplate-ui run check:printers` passes
- [ ] `npm --prefix apps/keyplate-ui run build` passes
- [ ] `cargo test --workspace` passes (if Rust code was modified)
- [ ] `cargo clippy --workspace --all-targets` has no new warnings
- [ ] Screenshots attached (for UI changes, with no personal data or real serial numbers)