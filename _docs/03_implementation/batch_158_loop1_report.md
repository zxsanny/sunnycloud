# Batch 158, loop 1: AZ-4442, AZ-4443, AZ-4444, AZ-4446, AZ-4447 (AZ-4445 stopped)

**Batch**: 158
**Tasks**: AZ-4442_mvp_caddyfile_follows_release_hardening, AZ-4443_mvp_web_folder_outside_checkout, AZ-4444_ci_runs_deploy_tests, AZ-4446_large_upload_test_helpers_in_support, AZ-4447_release_compose_file_public_alias; AZ-4445_key_group_test_reads_the_table stays in `todo/` (decision needed)
**Date**: 2026-12-02
**Tracker**: AZ-4442, 4443, 4444, 4446, 4447 → In Testing after the commit; AZ-4445 back to To Do
**Last cumulative review**: batches 155-157 (the next is due after batch 160)

Four parallel workers with exclusive file lists; the operator answered "yes ok on all" to the MVP reload, the MVP restart and the release compose file.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4442 | Done; live reload by the parent after the commit | `check-caddyfile.sh` 111 PASS (25 `mvp:`); the pre-change file, a copy without `encode` and a copy without the timeouts each fail | the remaining pins: backlog `mvp-caddyfile-check-remaining-pins` |
| AZ-4443 | Done; live restart by the parent after the commit | `web_publish` run 5 times on a scratch folder (switch, prune); `bash -n`/shellcheck clean | `mvp-web-deploy.sh` real build path not run (needs bun and wasm-pack) |
| AZ-4444 | Done | `deploy-tests.sh` runs all four checks; `test-deploy-tests.sh` (all-pass, subset, each failure position), `test-deploy-tests-real.sh` (the real Caddyfile passes, an h3 copy fails) | only a push shows the CI run |
| AZ-4445 | **Stopped**, nothing changed | n/a | the key table has no owner field; options in the spec's Status section; needs the owner |
| AZ-4446 | Done | `pipeline_large_upload` 3, `_account` 3, `_callers` 1, `_cleanup` 3; clippy clean | two other test files keep their own `LANES`/`MIB` |
| AZ-4447 | Done (file and static check); AC 3 not run | `check-release-compose.sh` 30 PASS; four seeded copies each fail the intended check | the stack run and the open decisions: backlog `release-compose-open-decisions` |

## Also in this batch

`scripts/ci/check_pinning.py` accepts the release compose file's image references (a `@${NAME_IMAGE_DIGEST:?...}` digest and the one
decoder tag variable), with three rejecting cases in its test.

## Code Review Verdict

`reviews/batch_158_loop1_review.md`: PASS_WITH_WARNINGS (1 High on the unshipped release file, 4 Medium, 7 Low); GO for the live MVP
edge; F4, F5 (root), F6, F8, F10 fixed.

## Decisions

Owner decisions are collected in `backlog/release-compose-open-decisions.md` and the AZ-4445 spec.

## Live MVP edge (2026-12-02, operator "yes ok on all")

Done by the parent in the runbook's order: (1) `mvp-web-deploy.sh --from src/web/dist` published the live build to
`sunnycloud-data/web/releases/20261202T081928Z` (index byte-identical); (2) Caddy only was recreated once (`compose up -d --wait
--force-recreate caddy`; `mvp-up.sh` was not run: it also migrates and starts the host processes). Result, probed on the host with
`--resolve`: `/` 200 with the CSP, a hashed asset 200 with `Content-Encoding: gzip`, `/API/x`, `/%61pi/x` and `//api/x` answer with the
SPA and the CSP, `/s/x` carries `Referrer-Policy: no-referrer`, `/api/v1/server-info` carries no CSP, `mvp-status.sh` shows `current ->
releases/20261202T081928Z`. **Not verified: the API routes and the WebSocket**: the MVP's api, worker and decoder processes have been
stopped since Nov 30 15:33 (before this batch; db and caddy were up), so `/api/v1/server-info` answers 502 as it did before the change.
They were left stopped; `mvp-up.sh` starts them. Rollback: restore the five files from `80dc4e2` and recreate Caddy (it mounts
`src/web/dist` again).

### MVP processes started (2026-12-02, operator: "start the mvp processes")

`scripts/dev/mvp-up.sh` rebuilt the release binaries (30 s), migrated (readyz: database, migrations, scheduler ok) and started api,
worker, decoder-interactive and decoder-general (all active, 0 restarts). Through the local Caddy (`--resolve`): `/api/v1/server-info`
200 without a CSP, `/API/x` answers the SPA with the CSP, the WebSocket upgrade on `/api/v1/realtime` reaches the API (401 without a
session). **Open (corrected, see below): the public hostname does not reach this host's Caddy.** From this host `https://drive.zxsanny.com/` answers
200 with the title `Forgejo: Beyond coding. We forge.` (`server: cloudflare`), and `/api/*` answers 403 `{"message":"Only signed in
user is allowed to call APIs."}`: that is Forgejo's own API message, not a Cloudflare rule (an earlier note here said Cloudflare; that
was wrong). `drive.zxsanny.com` and `zxsanny.com` resolve to the same Cloudflare addresses (104.21.77.156, 172.67.209.146), and the
local Caddy answers the same URL with the sunnycloud app (`--resolve` to 127.0.0.1) and holds a valid Let's Encrypt certificate for it
(issued 2026-11-21, valid to 2027-02-19), so the name pointed at this host on Nov 21 and the Cloudflare record or tunnel ingress for
it now leads to a Forgejo origin. Nothing in the repo or on this host changes that; it is a Cloudflare DNS/tunnel setting. The last
check of `mvp-up.sh` and `mvp-status.sh` fail for this reason. The `/` 200 of the earlier baseline probes was Forgejo too.
