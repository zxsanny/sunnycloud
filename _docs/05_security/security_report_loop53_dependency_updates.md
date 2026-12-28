# Security audit, loop 53: three small dependency updates

**Date**: 2026-12-28. **Scope**: the loop's diff (`src/Cargo.lock`, `deploy/docker/{api,worker,decoder}.Dockerfile`).
**Verdict**: PASS. Full audit because of the lite triggers T1 (Dockerfiles) and T4 (lock file, base images); no product code changed,
so the code review parts (injection, sign-in, rights, headers, outbound calls) have nothing new to look at.

| Check | Result |
|-------|--------|
| Known advisories, bans, licences, sources (`scripts/ci/audit.sh`) | pass; no new exception in `src/deny.toml` |
| Origin of the packages | every entry of the lock file comes from crates.io |
| Age of the new packages | `clap` 4.6.10 of 2026-11-24, `clap_derive` 4.6.9 of 2026-11-20, `syn` 3.0.10 of 2026-11-09, none withdrawn |
| Base images | same names and tags, only the digest is newer; both digests exist in their registry; the api and worker images stay on `nonroot` |
| Pins | `scripts/ci/check-pinning.sh` passes |
| Consumers of the images | api, worker (and its fake decoder for tests), decoder. No other file names these digests |
| Open `revisit-security` rows | none names this code |

## Found while checking
| # | Severity | Finding | What was done |
|---|----------|---------|---------------|
| 1 | Low | The pull requests brought `syn` 3.0.12 and `zbus` 5.19.1, both published the same day. `syn` runs inside every build, the live server's too, and a tampered release is usually found only after some days. Dependabot waits three days by default for the package it proposes, but `syn` came along with `clap` | older versions taken; entry 3 of `_docs/02_tasks/backlog/hygiene.md` says to check the date of every changed package |

Not checked: the contents of the two new base images were not run through an image scanner.
