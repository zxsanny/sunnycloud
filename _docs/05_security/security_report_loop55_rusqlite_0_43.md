# Security audit, loop 55: rusqlite 0.43

**Date**: 2026-12-29. **Scope**: the loop's diff (`src/Cargo.toml`, `src/Cargo.lock`). **Verdict**: PASS. Full audit because of the
lite trigger T4 (dependencies); no product code changed, so the code review parts have nothing new to look at.

| Check | Result |
|-------|--------|
| Why it matters | 0.42 and 0.43 fix several use-after-free bugs (sessions, change sets, column metadata, virtual tables) |
| SQLite itself | unchanged: `libsqlite3-sys` 0.39.1 and 0.40.0 carry the same `sqlite3.c`, 3.54.1 |
| Known advisories, bans, licences, sources (`scripts/ci/audit.sh`) | pass; no new exception in `src/deny.toml` |
| Age of the changed packages | `rusqlite` 0.43.0 of 2026-11-15, `libsqlite3-sys` 0.40.0 of 2026-11-11, `sqlite-wasm-rs` 0.6.3 of 2026-11-10, `rsqlite-vfs` 0.2.0 of 2026-09-20; none withdrawn, all MIT |
| Pins | `scripts/ci/check-pinning.sh` passes |
| Consumers | the desktop daemon's index and the phone backup's checkpoint store; the server does not use it |
| Open `revisit-security` rows | none names this code |

No finding.
