# Code Review Report

**Batch**: 158 (AZ-4442, AZ-4443, AZ-4444, AZ-4446, AZ-4447; AZ-4445 stopped) | **Date**: 2026-12-02 | **Verdict**: PASS_WITH_WARNINGS (1 High on an unshipped artefact, 4 Medium, 7 Low); **GO** for the live MVP edge

Full mode, one read-only pass by an independent agent (nothing run); findings checked by the parent.

| # | Sev | Category | File | Title | Outcome |
|---|-----|----------|------|-------|---------|
| F1 | High (release artefact only) | Bug, unverified | `deploy/compose.yml` | No equivalent of the test stack's `volumes-init`: the release socket and scratch volumes are root-owned and the services run as 10001/10002/10003 | Open: needs the release stack run (AZ-4447 AC 3) before the file is published; backlog `release-compose-open-decisions` |
| F2 | Medium (owner decision) | Security hardening | `deploy/compose.yml` | Decoders have no seccomp profile (dev and test apply `deploy/seccomp/decoder.json`) | Same backlog item |
| F3 | Medium (owner decision) | Security | `deploy/compose.yml` | The api's internal (8081) and ops (9090) listeners stay on 0.0.0.0 and the api is on `proxy`; the outline said bound to the backend address | Same backlog item; the release Caddyfile has no route to them (checked by `check-caddyfile.sh`) |
| F4 | Medium | Doc | `mvp_runbook.md` | `caddy reload` cannot work with `admin off` | Fixed: `compose up -d --force-recreate caddy` |
| F5 | Medium | Test gap | `check-caddyfile.sh` | The MVP root check passed `root * /srv/web` | Fixed: the root must be `/srv/web/current`; the other pins (`/s` Referrer-Policy, `try_files`, TLS 1.3, `request_body`, `acme_ca`) are in backlog `mvp-caddyfile-check-remaining-pins` |
| F6 | Low | Robustness | `mvp-lib.sh` | The release pruning could remove the target of `current` after a clock step | Fixed: the live release is skipped |
| F7 | Low | Ordering | `mvp-up.sh` | Running it before the first publish puts the placeholder page on the live site | Documented order in the runbook (publish first); not code-guarded |
| F8 | Low | Doc | README, ci_cd_pipeline.md, ci.yml step name | Said three checks, four run | Fixed |
| F9 | Low | Behaviour change | `Caddyfile.mvp` | A bare `/api` now goes to the API (it went to the SPA) | Noted: same as the release file |
| F10 | Low | Doc | `mvp_roadmap.md` | Still said Caddy serves `src/web/dist` | Fixed |
| F11 | Low | CI | `ci.yml` | The deploy checks run after `image-build`; `lint.sh` runs `compose config` on a clean checkout without `secrets-dev` | Watch the first CI run |
| F12 | Low | Helper move | `pipeline_download.rs`, `pipeline_media_streams.rs` | Still define their own `LANES`/`MIB` | Accepted (outside the task's file list) |

Found by the parent, not the reviewer: the repo-wide pinning check (`scripts/ci/check_pinning.py`, RESTRICT-30) rejected the four
image references of `deploy/compose.yml` (a digest that is a required variable, and the one decoder tag). Fixed narrowly: a
`@${NAME_IMAGE_DIGEST:?...}` digest and the exact `ghcr.io/zxsanny/sunnycloud-decoder:${SUNNYCLOUD_VERSION:?...}` tag pass,
nothing else; three new rejecting cases in `test-check-pinning.sh`. The decoder tag is a mutable tag the outline asks for: an owner
decision (backlog `release-compose-open-decisions`).

Checked and fine: the Caddyfile.mvp line-by-line against HEAD and the release file; route order; raw-URI matchers; encode placement;
the relative `current` symlink resolving inside the container; the atomic switch; every compose call going through the `compose()`
wrapper; `web-ci.sh` never writing `src/web/dist`; the helper move changed no assertion and lost no test.
