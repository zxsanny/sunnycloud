---
kind: queue-item
order: 900
source: found in passing (Dependabot pull requests 22 and 24, 2026-12-29; hygiene entry 3 of loops 56 and 57)
origin: agent
severity: medium
depends_on: []
status: claimed
loop: 61
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# Hygiene, loop 61: two library updates and the photo tests of the decoder

## Problem
1. `blake3` 1.8.7, which hashes every file, reads past the end of its input in the AVX2 and AVX-512 code. The extra bytes are
   thrown away, but the read can crash a program when the next memory page is not readable. 1.8.9 (2026-12-01) fixes it.
2. `maxminddb` 0.33.0 has a successor, 0.34.1 (2026-12-22), with fewer ways for a damaged database file to keep it busy.
3. Photo tests of the decoder fail with "expected a job response, got Silence" when other projects keep rig busy: they wait
   20 s for a photo job.

## Outcome
Both versions are on `dev`; the tests wait long enough for a photo or video job on a loaded host.

## Code sections
`src/Cargo.toml`, `src/vault-core/Cargo.toml`, `src/Cargo.lock`, `scripts/ci/layering.py` (`VAULT_PINS`),
`src/decoder/tests/common/media.rs`.

## Acceptance checks
1. No old version is left in the code; every package that the lock file changes is at least a week old.
2. Lint, the full Rust run with coverage, the vault core's own checks (its fixed test vectors included), audit, licence and
   pinning checks pass; CI green.
3. The photo tests pass ten times in a row beside other load, inside the power guard of rig.

## Constraints
No product code changes. No release. `blake3` is pinned exactly for the vault, so the pin moves in all three places together.

## Left out on purpose
`maxminddb` 0.35.0 (2026-12-28) is a day old. PostgreSQL 19 (pull request 23) is excluded by the owner's decision D90.
