# Security audit, loop 61: blake3 1.8.9 and maxminddb 0.34.1

**Date**: 2026-12-29. **Scope**: the loop's diff (`src/Cargo.toml`, `src/vault-core/Cargo.toml`, `src/Cargo.lock`,
`scripts/ci/layering.py`, one test helper of the decoder). **Verdict**: PASS. Full audit because of the lite trigger T4
(dependencies); no product code changed, so the code review parts have nothing new to look at.

| Check | Result |
|-------|--------|
| What they do here | `blake3` hashes every file and block and is used inside the vault core; `maxminddb` reads the place shown beside a sign-in |
| Why it matters | `blake3` 1.8.7 reads past the end of its input in the AVX2 and AVX-512 code (rig has AVX2). The bytes are thrown away; a crash is possible, none is known (its release notes) |
| Origin | both archives downloaded from crates.io; their SHA-256 equals the lock file |
| Source compared, `blake3` 1.8.7 to 1.8.9 | the build script is unchanged; changed are the assembly files, the hex conversion (now closer to constant time) and `platform.rs`, as the release notes say |
| `maxminddb` 0.33.0 to 0.34.1 | no build script; read by its change log only. `geo.rs` decodes only the library's own `geoip2::City`; the new limits concern `networks()`, `within()` and `verify()`, which we do not call |
| Age | `blake3` 1.8.9 of 2026-12-01, `maxminddb` 0.34.1 of 2026-12-22, none withdrawn. `constant_time_eq` 0.4.2 leaves the lock file; 0.6.2 was there already |
| Vault pin | moved together in `src/Cargo.toml`, `src/vault-core/Cargo.toml` and `VAULT_PINS` of `layering.py`; every other version of `blake3` stays banned |
| Advisories, bans, licences, sources (`scripts/ci/audit.sh`), pins (`check-pinning.sh`) | pass; no new exception in `src/deny.toml` |
| Vault test vectors (`vault-core-ci.sh native`, `wasm`, `licences`) | pass: the fixed vectors give the same results with 1.8.9 |
| Open `revisit-security` rows | none names this code |

No finding. The outside audit of the vault (N20) has not begun, so the version it will read is 1.8.9.
