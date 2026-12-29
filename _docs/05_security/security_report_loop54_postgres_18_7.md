# Security audit, loop 54: PostgreSQL 18.7

**Date**: 2026-12-29. **Scope**: the loop's diff, one image digest in 16 places (`deploy/compose.yml`,
`deploy/compose/compose.{dev,mvp}.yml`, `deploy/docker/api.Dockerfile`, `tests/compose.test.yml`, `.github/workflows/ci.yml`).
**Verdict**: PASS. Full audit because of the lite triggers T1 (Dockerfile, CI) and T4 (base image); no product code, setting, port,
right or header changed, so the code review parts have nothing new to look at.

| Check | Result |
|-------|--------|
| Why it matters | 18.7 (2026-11-12) closes a long list of security bugs, among them memory disclosure and row visibility errors; the live server has them until the next release |
| Origin | the official `postgres` image, tags `18-trixie` and `18.7-trixie`, digest `6ffe8a1f…` read from the registry |
| Age | image of 2026-12-26, PostgreSQL 18.7 of 2026-11-12 |
| Pins | `scripts/ci/check-pinning.sh`: 0 unpinned references; no old digest left in the code |
| Consumers | the database, its one-shot helpers, the data server's image, the test stacks and CI; all changed together |
| Open `revisit-security` rows | none names this code |

No finding. Not checked: the contents of the new image were not run through an image scanner.
