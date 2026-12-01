# Batch 152, loop 1: AZ-4416, AZ-4417, AZ-4418

**Batch**: 152
**Tasks**: AZ-4416_version_gate_update_url, AZ-4417_provider_config_and_ca_findings, AZ-4418_folder_store_removed_row_seq
**Date**: 2026-11-30 to 2026-12-01 (the host rebooted in the middle; the interrupted worker was resumed)
**Tracker**: AZ-4416, AZ-4417, AZ-4418 → In Testing after the commit (read back)
**Last cumulative review**: batches 149-151 (the next is due after batch 154)

Taken from the backlog because every dependency-ready todo task needs hardware this host does not have (Windows,
macOS, iOS and Safari, KVM, the reference machines: OPERATOR_TODO N4, N5). Three parallel workers; each Rust worker
built in its own target folder (deleted at the end).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4416 | Done | 11: gate and config tests; server `serve_start` 11 PASS (3 new); e2e-ctl variant test; browser FT-P-79 step 3 server half PASS in Chromium and Firefox (first time it runs) | none |
| AZ-4417 | Done | identity `config` 6 new, `doctor` 2 new; server `doctor_preflight` 2, `doctor_findings` 1, `command_config` 1, `serve_start` 1 new, each failing on the old code | the duplicate config rule: backlog |
| AZ-4418 | Done | `folder.removed.test.ts` (13 cases) and `realtime.applyChange.test.ts`; 1,044 web unit PASS | none |

## What was built

- **AZ-4416**: config key `update_url` (validated at start: http(s) only, set with the minimum version) reaches the
  version gate; api variant `version-gate` (minimum 99.0.0) and the browser case that checks the upgrade notice, the
  426 body and that nothing follows it; contracts `server_info.md` 1.2.0, `http_server.md` 1.6.1.
- **AZ-4417**: a provider with only some of its keys set refuses the start naming each missing key (also beside a whole
  provider); `doctor` shows a missing CA as one providers Fail with every other finding (also full `doctor`: 01's
  accounts are their own service, so `doctor` builds no sign-in service; `serve` still refuses without a CA); the
  admin invite/setup commands are not blocked by a half provider; the CA remedy only for a missing CA; the Rules
  text on secrets (file only) corrected in `lib.rs` and the helper doc.
- **AZ-4418**: the folder store remembers where a removed row left (held rows; others only while a request is in
  flight; capped at 5,000; kept over a reload; cleared on open); a pushed move-away or delete records its feed position
  (`realtime.ts`); a PATCH answer for a node this client deleted is ignored.
- **Parent**: `realtime.ts` passes the frame's position; the wiring check `pipeline_large_upload` follows the new
  accounts binding; the dev database container got a restart policy (it had gone down with the Docker restart);
  gotcha for `getByText` regex anchors; `bun.lock`: `cross-spawn` 7.0.6 to 7.1.0 (a critical advisory published
  between runs against a dev-only package, Windows-only; `bun audit` is clean again, no other lock change).

## Code Review Verdict

`reviews/batch_152_loop1_review.md`: FAIL (1 High, 2 Medium, 4 Low); one fix round, then PASS_WITH_WARNINGS.

## Decisions

None.

## Test Suite

- Web unit: 82 files, 1,044 PASS; svelte-check 955 files, 0 errors; eslint clean; prettier clean.
- Browser, profile `web`: 157 PASS, 2 FAIL (the new version-gate case, from a text match that could not match the
  notice's padded text; fixed); `web-errors.spec.ts` alone afterwards 14 PASS, 0 skipped.
- Core profile: 172 PASS, 78 skipped (hardware or tier), 0 FAIL.
- CI-parity: `rust-lint.sh` 9/9 PASS; `test_hold` PASS; `check-pinning`, `check-licence`, `check-no-sql-now`,
  `check-db-gates` PASS; scratch web build PASS (`src/web/dist` untouched); generated client unchanged; `bun audit`
  clean after the lock fix. Coverage run: 4,537 tests, 4,536 PASS, 1 FAIL (`writer_floor::concurrent_preallocated_
  creates…`, load-sensitive, PASS alone twice), so the 75 %/90 % gate was not computed. Vault and test-clock legs:
  `pipeline_large_upload::ac6…` (a source-text wiring check, fixed for the new binding) and `migrate_interrupted`
  (commit `d073345`, outside this batch). Not green, outside this batch: `check-audit-sql.sh`, same commit.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | A plain secret variable is accepted and ignored; sc_config's provider rule duplicates 01's | AZ-4417 | Backlog `config-refuse-plain-secret-variable` | clear |
| 2 | The page returns to Chromium's save dialog if the name used `TransferService.download` (batch 151, unchanged) | — | owner question stays open | unclear |

## Commit

`[AZ-4416] [AZ-4417] [AZ-4418] Update URL key, provider refusals, folder store removals`. Body: one line + `Loop: 1`.

## Next

Cumulative review of batches 152-154 after batch 154; more agent-ready backlog items.
