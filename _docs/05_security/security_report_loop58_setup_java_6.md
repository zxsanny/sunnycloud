# Security audit, loop 58: actions/setup-java 6.3.0

**Date**: 2026-12-29. **Scope**: one line of `.github/workflows/ci.yml` (job `mobile`). **Verdict**: PASS. Lite trigger T4 (dependencies).

| Check | Result |
|-------|--------|
| What it does here | installs Temurin 21 on the CI machine that builds the phone app |
| Pin | by commit, `d1374f8a…`; the tag `v6.3.0` of `actions/setup-java` points at that commit |
| Age | 2026-11-14 |
| Inputs | `distribution` and `java-version`, unchanged; no cache and no signing key passes through it |
| What the job may do | unchanged |

No finding.
