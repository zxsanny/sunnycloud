# Batch Report

**Batch**: 208
**Tasks**: AZ-4619_third_party_notices_source
**Date**: 2026-12-12
**Tracker**: AZ-4619 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4619_third_party_notices_source | Done | `licences/` (new: `about.toml`, `about.hbs`, `extra/` three entries, README), `scripts/licences/` (new: `notices.sh`, `check-notices.sh`, `lib.sh`), `scripts/ci/install-tools.sh` (cargo-about 0.9.3) | Script runs below; shellcheck clean; check-pinning 0 | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 Rust notices per crate graph | Pass | `mobile_backup --features uniffi` on the three Android targets: 106 entries, no HTML entity left (licence names were escaped until `{{{name}}}`) |
| AC-2 hand-written entries per app | Pass | mobile: Android libraries, EFF, Manrope; web (sync-core-wasm on wasm32): 19 entries, EFF only |
| AC-3 check fails on a missing entry | Pass | web file without the EFF line: exit 1, "lacks the entry 'EFF large wordlist'"; complete files: exit 0 |
| AC-4 unknown licence fails | Pass | config without MPL-2.0: cargo-about exit 1, "failed to satisfy license requirements" at uniffi's `license = "MPL-2.0"` |

`install-tools.sh cargo-about` downloaded, verified the SHA-256 and installed 0.9.3; a second run reports it installed.
