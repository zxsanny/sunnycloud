# Code Review Report

**Batch**: 155 (AZ-4427, AZ-4428, AZ-4429, AZ-4430) | **Date**: 2026-12-01 | **Verdict**: PASS_WITH_WARNINGS (0 Critical, 0 High, 2 Medium, 7 Low)

Full mode, all seven phases, one read-only pass by an independent agent; findings checked by the parent.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Medium | Spec-Gap | `tests/consumer/suites/media/test_media_pipeline.py:141` | "The release decoder image cannot make the runner exit hostile-class" is doubtful: `10_decoder/tests.md:178` measured `LimitExceeded{pixels}` with a restart for a 30000x30000 PNG on the release image | Fixed in the backlog item: cause = no oversized-PNG fixture in `tests/`, try that first |
| 2 | Medium | Docs | `10_decoder/tests.md:20,352`, `scripts/ci/README.md:92` | Still said the dev/test decoder services have no restart policy | Fixed: G-10-9 now only the CPU count |
| 3 | Low | Risk | `ctl_actions.py`, `ctl_worker.py` | `unless-stopped` and the e2e-ctl kill/stop actions: a manual kill counts as stopped by hand, so no restart | Confirmed by the core and h2 stack runs |
| 4 | Low | Risk | `tests/compose.h2.yml` | The fake decoders keep `restart: "no"` | None |
| 5 | Low | Bug | `deploy/tests/from-digests.sh:17` | `sed \| head -n 1` under `pipefail` can abort on a second `ARG NAME=` line | Fixed: `sed -n -E "s/...//;T;p;q"` |
| 6 | Low | Correctness | `from-digests.sh:17` | The ARG lookup scans the whole file; a caller's override is not checked | Accepted, documented in the file header |
| 7 | Low | Edge case | `from-digests.sh:16-27` | `FROM --platform=...` and `FROM scratch` fail closed (old behaviour) | None |
| 8 | Low | Test quality | `doctor_findings.rs:~158` | The test name says healthy but asserts exit 2; a blackholed resolver could give `TimedOut` instead of `Unresolved` | Kept: `.invalid` never reaches a resolver that blackholes; name kept |
| 9 | Info | Scope | `command_config.rs:394-466` | Unit tests in the production crate still use `cloud.example.org` (no network call) | None |

## Checked and fine

- Both decoder services carry the policy per service (not on the shared `x-hardened` anchor); `variants.rs` asserts it.
- The two config keys are gone everywhere (code, deploy, tests, docs); the lists are compiled in `ffprobe.rs`; the refusal is the existing unknown-setting path.
- No `cloud.example.org` left in `src/server/tests`; no production file changed for AZ-4429; offline proof under `unshare -rn`.
- A plain `FROM image:tag` still fails the lint; ten planted cases pin the rule.
