# Code Review Report
**Batch**: AZ-4659_vault_encrypted_names | **Date**: 2026-12-16 | **Verdict**: PASS

## Findings

None open. Found and fixed before this report:

| # | Severity | Category | File | Title |
|---|----------|----------|------|-------|
| 1 | Low | Maintainability | `src/shared/clock/src/time.rs` | Two helpers were compiled without their callers: a build of `sc_clock` without `runtime` warned about unused code. They now have the condition of their callers |
| 2 | Low | Maintainability | `src/vault-core/src/name.rs` | The doc comment of `server_suffix` promised that it begins with ` (conflict copy`; a copy of a copy can begin with a cut piece of the earlier suffix |

## Checked

- **Spec**: all four acceptance criteria have a test (batch report, AC Coverage); the contracts match the signatures.
- **Security**: the name is authenticated before it is read; the kind of entry and the vault are bound; no error text and no
  `Debug` output carries a name; the key of the names and the key that the cipher makes from it are gone from memory after
  both operations (`tests/wiping.rs`, both builds). The nonce is random at every call, 24 bytes.
- **Known limits, accepted by D54 and R35**: a server can swap the names of two folders, or send an older name of an entry.
- **Architecture**: the shipped crate still imports nothing of sunnycloud; only its tests use `sc_names` and `sc_clock`
  (`module-layout.md` says so now).
