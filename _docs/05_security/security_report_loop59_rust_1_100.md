# Security audit, loop 59: Rust 1.100.1

**Date**: 2026-12-29. **Scope**: the loop's diff. **Verdict**: PASS. Full audit because of the lite trigger T4 (dependencies).

| Check | Result |
|-------|--------|
| Compiler | 1.100.1 of 2026-11-27, pinned in `src/rust-toolchain.toml`, the three images and two dev scripts |
| Build image | `rust:1.100.1-trixie`, pinned by digest `d8efef41…`; it builds only, the running images do not contain it |
| Packages | none added or updated; `sc_config` no longer names `serde`, two unused entries of the workspace list are gone |
| Product code | the changes the new lints ask for: `chunks_exact` with a fixed size became `as_chunks`, `fetch_update` became `try_update` (the same behaviour, new names) |
| Key handling | `vault-core/src/recovery.rs` and `04_blobstore/src/keyring/` still work on slices of the same wiped buffers, no new copy; the wiping tests pass |
| Lints | none switched off |
| Error logs | `log_error!` takes its values once, before the event: the same line as before (the tests of the log and of opaque 500 answers pass), and the coverage counts it |
| New check | content whose devices are offline answers with `reason: holders_offline`, missing content without it |
| Known advisories, bans, licences, sources, pins | pass |

No finding.
