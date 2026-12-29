# Security audit, loop 56: maxminddb 0.33

**Date**: 2026-12-29. **Scope**: the loop's diff (`src/Cargo.toml`, `src/Cargo.lock`). **Verdict**: PASS. Full audit because of the
lite trigger T4 (dependencies); no product code changed, so the code review parts have nothing new to look at.

| Check | Result |
|-------|--------|
| What it does here | the place shown beside a sign-in (`01_identity/src/geo.rs`), read from a local database file that the server owner installs |
| Why it matters | 0.32.0 could return a wrong value or an error for some records |
| The breaking change (hand-written Serde visitors) | does not reach us: `geo.rs` decodes only the library's own `geoip2::City` |
| Known advisories, bans, licences, sources (`scripts/ci/audit.sh`) | pass; no new exception in `src/deny.toml` |
| Age of the changed packages | only `maxminddb` 0.33.0 changes, of 2026-11-12, not withdrawn |
| Pins | `scripts/ci/check-pinning.sh` passes |
| Consumers | `sunnycloud-identity`, and through it the server |
| Open `revisit-security` rows | none names this code |

No finding.
