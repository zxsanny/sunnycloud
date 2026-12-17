# Code Review Report
**Batch**: AZ-4013_vault_wasm_adapter, AZ-4014_vault_uniffi_adapter | **Date**: 2026-12-16 | **Verdict**: PASS

## Findings

None open. Found and fixed before this report:

| # | Severity | Category | File | Title |
|---|----------|----------|------|-------|
| 1 | Medium | Maintainability | `src/web/eslint.config.js` | A second `no-restricted-properties` entry replaces the first one for the same files, so the rule against `Math.random` would have dropped the rule against `document.cookie` in the vault module. Both are named there now |
| 2 | Low | Maintainability | `deploy/docker/api.Dockerfile`, `.dockerignore` | Only `wasm/pkg` was copied and ignored; a local vault module would have entered the image's context, and the built one would have been left out |

## Checked

- **Spec**: the criteria of both tasks and D53 have evidence (batch report, AC Coverage); what needs a Mac says `NOT-RUN(H-MAC)`.
- **Security**: one place holds every key behind the exports, and `lock` empties it, also after a panic in another call; the
  comparison with the known vault comes before the key derivation; a record that cannot be read is refused and does not count
  as "never seen"; random bytes from the page are wiped after one use and an array of zeros is refused; passphrases and
  recovery keys are wiped inside the module. The caller's own copies are out of reach and the contract says so.
- **Two files with the same calls** (`web.rs`, `phone.rs`): the attribute macros, the argument types and the source of random
  bytes differ; everything else is shared in `session.rs`.
- **Architecture**: the core stays `no_std` without these features; no release build links the crate.
