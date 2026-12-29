# Security audit, loop 60: Bun 1.5.0

**Date**: 2026-12-29. **Scope**: the loop's diff. **Verdict**: PASS. Full audit because of the lite trigger T4 (dependencies).

| Check | Result |
|-------|--------|
| What it does here | builds the web app, runs its tests, and runs the Word engine in the locked `office` container of the server |
| Age | 1.5.0 of 2026-12-18; `@types/bun` and `bun-types` 1.5.0 of 2026-12-18 and 19, types only |
| Pins | three images by digest; the release zip by SHA-256, equal to the entry in the release's `SHASUMS256.txt` |
| Lock files | only `@types/bun` and `bun-types` change |
| The jail | unchanged; the Word engine opens, edits and saves in it with the new Bun, below its memory limit |
| `bun audit`, `scripts/ci/audit.sh`, `scripts/ci/check-pinning.sh` | pass |

No finding.
