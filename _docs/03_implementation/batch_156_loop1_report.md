# Batch 156, loop 1: AZ-4431, AZ-4432, AZ-4433, AZ-4434, AZ-4435

**Batch**: 156
**Tasks**: AZ-4431_config_ceilings_every_environment, AZ-4432_identity_provider_keys_one_table, AZ-4433_web_version_refuses_non_semver, AZ-4434_folder_store_removal_one_structure, AZ-4435_csp_policy_one_source
**Date**: 2026-12-02
**Tracker**: AZ-4431 to AZ-4435 → In Testing after the commit
**Last cumulative review**: batches 152-154 (the next, for 155-157, is due after batch 157)

Five backlog items taken as tasks. Three parallel workers with exclusive file lists (config and identity; web; deploy and edge checks).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4431 | Done; `check_limits` and `FAR` kept on purpose | `sc_config` 79, identity config 87, worker 78, decoder-runner lib 141; the AZ-4431 cases fail on the old code; server vault and test-clock legs PASS but for the old `migrate_interrupted` | backlog `decoder-limit-keys-table-ranges` retires `check_limits` |
| AZ-4432 | Done | the identity config tests; `command_config` 14 (its source scrape needed the closure parameter named `settings`) | none |
| AZ-4433 | Done | `version.test.ts` (refused: `v1.2.3`, `1.2`, `1.2.3-rc.1`, `1.0.0+build`, ...; passes: `0.0.0-ci`, `0.0.0-dev`, `dev`, `vite-fix`, `1.2.3`) | the spec said "one or two dots", which would refuse `0.0.0-ci`; the rule is "optional v, two numeric components" |
| AZ-4434 | Done | vitest 1066 PASS; web profile 159 PASS | a node deleted here stays out for PATCH answers only; a pushed Change or reload with a higher `seq` lists it again |
| AZ-4435 | Done | `check-caddyfile.sh` PASS (with docker); consumer edge suite inside core 178 PASS | the consumer container cannot read `deploy/`: `edgekit.py` keeps one literal copy, checked against `csp.txt` |

## What was built

- **AZ-4431**: the shared table binds a duration's ceiling in every environment (floor in production only); the worker's `TimerRange`, 01 identity's `check_ceiling` are gone; `session_cache_ttl` got the 0s..3s range 01 enforced by itself. Docs updated.
- **AZ-4432**: one `PROVIDERS` table drives the partly-configured refusal and the provider build.
- **AZ-4433**: `version.mjs` refuses a VERSION that looks like a release but is not strict semver.
- **AZ-4434**: `removedAt` (with a `deleted` marker) and the in-flight counter are the whole removal memory; one cap.
- **AZ-4435**: `deploy/compose/csp.txt` is the source; `Caddyfile.mvp` now carries the same policy (it gains `object-src 'none'` at its next reload, the operator's step); `check-caddyfile.sh` fails if a copy differs.

## Code Review Verdict

`reviews/batch_156_loop1_review.md`: PASS_WITH_WARNINGS (1 Medium, 6 Low); the Medium and two Low fixed.

## Known red, not from this batch

`migrate_interrupted` (vault and test-clock legs) and `check-audit-sql.sh` from commit d073345.

## Decisions

None.

## Coverage run (after the commit)

`scripts/ci/check-coverage.sh`: 4575 tests, 4573 passed, 2 failed (`decoder-runner probe_facts playlists_and_concat_files_...`,
`http-api sharing uniform every_missing_expired_revoked_or_deleted_link_answers_the_same_404`); both pass alone. The
coverage percentage was not computed (the gate stops on the failures), as in batches 152, 154 and 155.
