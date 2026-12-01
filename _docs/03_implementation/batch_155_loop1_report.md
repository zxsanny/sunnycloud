# Batch 155, loop 1: AZ-4427, AZ-4428, AZ-4429, AZ-4430

**Batch**: 155
**Tasks**: AZ-4427_decoder_compose_restart_unless_stopped, AZ-4428_remove_dead_decoder_whitelist_keys, AZ-4429_server_tests_public_url_stays_on_host, AZ-4430_deploy_lint_decoder_arg_base
**Date**: 2026-12-01
**Tracker**: AZ-4427 to AZ-4430 → In Testing after the commit (read back)
**Last cumulative review**: batches 152-154 (the next is due after batch 157)

Four backlog items taken as tasks (the todo tasks still need hardware this host does not have: OPERATOR_TODO N4, N5).
Three parallel workers with exclusive file lists, each in its own target folder (deleted before the checks).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4427 | Done, AC 3 not met | compose flags case (`variants.rs`, ignored, renders `docker compose config`) PASS; core profile 178 PASS with the policy, including the kill and stop cases | the e2e hostile-class restart case stays skipped: no fixture makes the shipped decoder exit hostile-class; backlog `e2e-hostile-class-decoder-restart-trigger` |
| AZ-4428 | Done | `removed_keys.rs` 3 (all fail on the old table); `sc_config` all PASS | none |
| AZ-4429 | Done | doctor_findings 7, doctor_preflight 4, doctor_command 7 and 17 other server test files PASS; the doctor files PASS inside an empty network namespace (`unshare -rn`) | the healthy-stack doctor test now expects exit 2 (the `.invalid` URL gives a `public_url` Fail) |
| AZ-4430 | Done | `check-from-digests.sh` 11 PASS (4 accepted, 6 rejected, the real Dockerfile); `lint.sh` PASS | none |

## What was built

- **AZ-4427**: `restart: unless-stopped` on `decoder-interactive` and `decoder-general` of `compose.dev.yml` and
  `tests/compose.test.yml` (per service: the `x-hardened` anchor is shared by api, worker and the one-shots); the
  fake decoders and the MVP stay as they were; the compose-flags case asserts the policy.
- **AZ-4428**: `decoder_format_whitelist` and `decoder_codec_whitelist` removed from the config table and the docs (the
  lists are fixed in `ffprobe.rs`); a variable that still sets one is refused as an unknown setting.
- **AZ-4429**: the server tests' public URL is `https://cloud.sunnycloud.invalid` (never resolves, no network); the
  doctor tests assert the real `public_url` and `proxy` findings.
- **AZ-4430**: `deploy/tests/from-digests.sh` (`FROM ${ARG}` passes when the ARG default is a digest or an earlier
  stage), used by `lint.sh`; `check-from-digests.sh` pins the rule.

## Code Review Verdict

`reviews/batch_155_loop1_review.md`: PASS_WITH_WARNINGS (2 Medium, 7 Low); the two Medium and the `sed | head` pipe fixed.

## Decisions

None.

## Test Suite

- Web unit: not rerun (no web change). Browser, profile `web`: 159 PASS.
- Core profile: 178 PASS, 78 skipped, 0 FAIL, on a quiet host (1 h 05 m).
- Vault and test-clock legs: only `migrate_interrupted` fails (commit `d073345`, outside this batch). `rust-lint.sh`,
  `deploy/tests/lint.sh`, `check-from-digests.sh`, `test_hold`: PASS.
- Coverage runs (2): 4,572 tests each, one different failure each (`hold_wake::a_hundred_parked_holds…`, then `sc_db interrupted::a_killed_no_transaction_migration…`); `hold_wake` PASS alone twice. The 75 % / 90 % gate was not computed (as in batches 152 and 154).
