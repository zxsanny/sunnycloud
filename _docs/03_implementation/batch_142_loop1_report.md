# Batch 142, loop 1: AZ-3865, AZ-3971, AZ-4007, AZ-4006

**Batch**: 142
**Tasks**: AZ-3865_decoder_integration_suite, AZ-3971_sync_real_server_suite, AZ-4007_vault_core_skeleton, AZ-4006_envelope_client_meta_spike
**Date**: 2026-11-28
**Tracker**: AZ-3865, AZ-4007 → In Testing after the commit (read back); AZ-3971, AZ-4006 back to To Do with a comment (AZ-3971 waits for AZ-4400 and D11, AZ-4006 for D9); remediation tickets AZ-4400 and AZ-4401 created in To Do
**Last cumulative review**: batches 137-139 (the next is due now: 140-142)

Three parallel workers with disjoint owned paths and their own cargo target folders (decoder with its own image tags
`sunnycloud-decoder:w142*`; sync core with the e2e stack, the only user of it in this batch; vault), then one fix round
each after review. The parent fixed the per-job wall limit of the decoder (found by the measurements), applied the
shared-file changes and ran the four design decisions through independent second opinions.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-3865 | Done | container suite 59 of 59 (gate), 8 `measure_*` and 1 `known_failure_` out of the gate; `decoder-runner` 251 (+ `test-freeze` 258) | AC-4 media legs on owner phone files NOT-RUN(DATA); IT-10-20 metadata bomb is decision D10 |
| AZ-3971 | Partial, stays in todo | real-stack suite: 9 PASS, 2 FAIL (the two open items), 3 legs NOT-RUN; `sync-core` 248 | AC-3 `current` waits for AZ-4400 (D12, applied); AC-6 waits for D11; AC-1 finish bound and AC-2 NOT-RUN(NO-SERVICE), 50 GiB NOT-RUN(C-LARGE) |
| AZ-4007 | Done | `vault-core` 23 (24 with every native feature); CI script legs native, wasm, uniffi, licences OK | Swift leg NOT-RUN(H-MAC) (release gate of v1.2 only) |
| AZ-4006 | Partial, stays in todo | spike record; lengths measured on PostgreSQL 18 | the JSON form and key rule are owner decision D9; `file_id` undefined (`vault_format.md` open point 8) |

## What was built

- **AZ-3865**: the gaps of harness H3 over the existing container suite: the IT-10-20 red-team corpus (DS-16 by its
  recipe: SVG and PDF as PNG, a real 30000x30000 PNG, a 20 GiB sparse MP4, a cut HEIC, playlists; environment canaries
  from the container's real environment; controls afterwards; restart exactly on hostile-class answers), IT-10-13b
  (the default 90 s stall kill), the character-device case of IT-10-17, the IT-10-9 argv check, tighter IT-10-13a,
  IT-10-19 and IT-10-7 bounds, and an AC-1 check that the Compose decoder services carry the seccomp profile and the
  isolation flags (closes the spec's flagged concern). Eight `measure_g_10_8_*` cases and a cgroup `memory.peak`
  reader for the metadata-bomb decision.
- **Decoder product fix (parent)**: the wall limit now bounds the job, not each child (`src/decoder/src/exec.rs`,
  `handler.rs`, `video.rs`): a hostile photo held a slot for 218 s against the 120 s `photo_job_timeout`; now 120.01 s.
- **AZ-3971**: a real-server suite for the sync core (`src/sync-core/tests/real_stack/`, support in `stack_support/`
  with an HTTP/2 fault proxy that drops an answer, refuses after N answers or resets the connection at a byte offset;
  driver `tests/tools/sync-core-suite.sh`, one throwaway container per case); ST-13-3 on the scripted fake
  (`malicious_server.rs`). **Product fix**: the batch commit body used the DTO's members (`parent`, `file_hash`,
  `import_hint: null`) and every batch got 400 from the real server; it now sends the server's members, and
  `import_hint` only as a boolean (a non-boolean is refused before anything is staged).
- **AZ-4007**: the CI script follows `CARGO_TARGET_DIR` (it read a possibly stale library), the Swift leg no longer
  prints OK after NOT-RUN, a no-std feature check of the linked core tree, constants compared with the contract files.
- **AZ-4006**: envelope 104 bytes; both candidate JSON forms fit the existing 4,096-byte `client_meta` CHECK (183 or
  161 bytes stored) with no migration.

## Code Review Verdict

PASS_WITH_WARNINGS after one auto-fix round: `reviews/batch_142_loop1_review.md`. Fixed: one High (IT-10-20 accepted
any error code), the per-job wall bug, `import_hint`, and the Medium and Low test-strength findings of both suites.
Sync finding 3 (the `log`-crate records of reqwest and rustls missing from the case log): fixed in a second round with a small `log::Log` adapter in the suite's case log (`log` 0.4.35 as a dev-dependency, already in the lock, no new package); the case logs now hold reqwest and rustls-platform-verifier lines, 0 sentinel hits.

## Decisions

| id | question | outcome |
|----|----------|---------|
| D9 | Vault envelope JSON form and key rule (AZ-4006) | open (OPERATOR_TODO); second opinion differed from the first draft |
| D10 | PNG metadata bomb: accept a bounded render or refuse (G-10-8) | open; second opinion agreed (accept); measured: every variant typed |
| D11 | Lookup answers have no `size` (AZ-3971 AC-6) | open; second opinion differed (drop it from the client type) |
| D12 | `edited_since` carries the current revision (AZ-3971 AC-3) | applied as safe to accept unread: remediation task AZ-4400 in todo |

Settled by the spec, no question: the sparse video's transcode answers `EncoderFailed` (`components/10_decoder/description.md:30`, 09 `description.md:73`); IT-13-5's proxy reset is not `shape-flaky` (stays NOT-RUN).

## Test Suite

- CI-parity: PASS. `rust-lint.sh` all 9 steps (steps 8-9 rerun with `psql` on `PATH`: the host has no PostgreSQL 18
  client, so `psql`/`pg_dump`/`pg_restore` ran through wrappers into the dev database container, scratchpad only, as in
  batch 140). Whole workspace under llvm-cov nextest: 4,460 tests, 4,456 passed, 4 failed at load 22-115
  (`writer_floor::concurrent_preallocated_creates_...` measured the host's real free space while other work wrote to
  it; `pipeline_tree_conflicts::ac74_...` 500s under 1,000 concurrent commits; `serve_stop::sigterm_...` a long-poll
  without a response head; `purger budget::it_07_11_...` a transaction open 1.84 s); all 4 passed alone (4 of 4, load
  20), none is in a crate this batch changed. Coverage gate on that run's data: 89.63% overall, all 16 critical paths
  at or above their floors. Vault, test-clock and http-api test-clock legs green.

- Decoder container suite on the rebuilt images: 59 of 59 in 346 s; IT-10-13a 2.96 s (harness) / 3002 ms (log),
  IT-10-13b 90 s, IT-10-19(b) idle 0.23 s. Metadata bombs: every variant typed; worst peak 1,800 MiB of 2 GiB.
- Sync real-stack suite (final binary, core stack): AC-4, AC-5, AC-7, AC-8, AC-9, AC-10 PASS; 5 GiB upload Published
  with the local hash (37 ms from the last block to Published, unshaped, informational); resumed download within its
  byte bound; cancel of 3 uploads within 1 ms; RSS peak 31.5 MB (limit 150); 0 sentinel or token hits in 34 files.
- `image_render::a_heic_with_a_rotation_transform_comes_out_upright` failed once (`OutputInvalid`) at load about 40 and
  passed on the rerun (251 of 251), as in batch 141; three `test-freeze` timing cases failed once at load 72 and passed
  3 of 3 alone and in a full rerun at load 9.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | A valid PNG with a 1 GiB zTXt bomb renders a thumbnail without metadata; IT-10-20 says every hostile item fails. | IT-10-20, G-10-8 | D10 (owner). | unclear |
| 2 | The dev and test Compose decoder services have no `restart: unless-stopped`, so a hostile-class exit leaves the decoder stopped there. | 10 description:43,93, G-10-9 | Backlog `compose-decoder-restart-unless-stopped`. | clear |
| 3 | `decoder-general` gets 2 CPUs in the dev Compose file; the spec says 4 (batch 109 F6, still open). | environment.md:36, ST-10-1 | Left with feature-assess. | unclear |
| 4 | The interactive container's memory (2 GiB) equals `photo_memory`; the kernel OOM killer acts before the runner's guard; the answer stays typed only because the kernel picks the `vips` child. | 10 description:96,122 | Left with feature-assess (sizing). | unclear |
| 5 | The wall limit applied per child, not per job (218 s against 120 s). | 10 config `photo_job_timeout` | Fixed (parent), proving test. | clear |
| 6 | The batch commit body did not match the server; every batch got 400. | `api_v1_surface.md` Commits, open point 29 | Fixed, proving test; the fake is strict now. | clear |
| 7 | Lookup answers have no `size`; every real lookup fails. | open point 29 | D11 (owner). | unclear |
| 8 | `EditedSince{current}` is always `None`; the server drops the value. | `sync_api.md` open point 2 | D12 applied: AZ-4400. | clear |
| 9 | `lookup_revisions` does not check that each answered hash was asked for. | 13 ST-13-3 | Backlog `sync-lookup-answer-membership-check`. | clear |
| 10 | e2e-ctl's 180 s limit on `db-restore` kills `run.sh reset` but not its copy step; under heavy IO the stack is left half reset. | `tests/tools` ctl | Leftover `2026-11-28_az-3971-not-run-legs.md`. | clear |
| 11 | IT-13-16 case C (name taken at commit by another device) has no leg; AZ-3971 AC-7 names A and B. | 13 tests.md:141 | Out of this task's scope, recorded. | clear |
| 12 | `file_id` is bound by both vault AADs but defined nowhere; a client-chosen id would add 16 bytes to the envelope. | `vault_format.md` | Open point 8, frozen with the format. | unclear |
| 13 | The `wasm` feature of vault-core pulls std (`wasm-bindgen` default features). | 19 section 1 | Recorded in the contract. | clear |

## Commit

`[AZ-3865] [AZ-3971] [AZ-4007] [AZ-4006] Decoder H3 corpus, sync real-server suite`. Body: one line + `Loop: 1`.

## Next

Cumulative review of batches 140-142 done (`cumulative_review_batches_140-142_loop1_report.md`: PASS_WITH_WARNINGS, remediation AZ-4401 and backlog items). Then batch 143: the next ready tasks, AZ-4400 and AZ-4401 first.
