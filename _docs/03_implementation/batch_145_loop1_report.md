# Batch 145, loop 1: AZ-3971, AZ-4008, AZ-4006, IT-10-20 (owner decisions D11, D13, D9, D10)

**Batch**: 145
**Tasks**: AZ-3971_sync_real_server_suite (D11), AZ-4008_passphrase_policy (D13), AZ-4006_envelope_client_meta_spike (D9), the IT-10-20 metadata-bomb case (D10, AZ-3865 done); backlog `sync-lookup-answer-membership-check`
**Date**: 2026-11-29
**Tracker**: AZ-3971, AZ-4008, AZ-4006 → In Testing after the commit (read back); AZ-3799 commented (postponed, N1); new AZ-4403 (MVP secrets, waits for D15) and AZ-4405 (remediation: worker log fields) in To Do
**Last cumulative review**: batches 143-145, this batch (`cumulative_review_batches_143-145_loop1_report.md`)

The operator answered the four open decisions on 2026-11-29 after a re-explanation: D11 the client drops `size`, D10
accept the bounded render, D13 the EFF large wordlist, D9 one `vault_envelope` string (the re-explanation's letters
differed from the OPERATOR_TODO rows for D11 and D9; the rows record the meaning). The operator also postponed N1 and
asked where the project's own secrets live (AZ-4403, decision D15). Three parallel workers with disjoint owned paths
(sync, vault, decoder tests); the parent applied D9 (docs only), the N1 postponement, the review fixes and the shared docs.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-3971 | Done | `sync-core-proto`, `sync-core`, `mobile_backup`, `sync-core-wasm` 438 + 2 new (review fix); real stack IT-13-14 (AC-6) PASS: 2,500 files, lookups of 1000, 1000 and 510, all found | AC-1 finish bound and AC-2 NOT-RUN(NO-SERVICE), AC-1 50 GiB NOT-RUN(C-LARGE) (leftover `2026-11-28_az-3971-not-run-legs.md`) |
| AZ-4008 | Done | `vault-core` 54 with `passphrase-policy`, 23 default; CI legs native, wasm (35 tests on node, 30 s), licences OK | AC-4's chi-square runs the draw, lookup and join without the strength check (the full path takes about 160 s against IT-19-9's 60 s; one full run gave the same p = 0.69) |
| AZ-4006 | Done | decision record | the constant length is final with the format freeze (E-29/c01, `vault_format.md` open point 8) |
| IT-10-20 (D10) | Done | six gated cases `it_10_20_metadata_bomb_*` 6/6 on `sunnycloud-decoder:w144` after the review fix; whole gate 68/70 before it (2 host-load failures, both pass alone) | the 99 zero-filled chunks stay `measure_` (they run the whole 120 s photo wall) |

## What was built

- **D11 (sync)**: `RevisionRef` drops `size` (`sync-core-proto` 2.0.0, Kotlin bindings regenerated, which also picked up
  a doc comment batch 143 changed without regenerating). The lookup answer is checked against its request: a hash not
  asked in that chunk, a revision repeated within one answer, or one revision named for two hashes across chunks is
  `ProtocolViolation`; one hash may name several live files. The fake answers the server's literal JSON.
- **D13 (vault)**: `generate_passphrase` on the EFF large wordlist, committed byte for byte
  (`src/vault-core/data/eff_large_wordlist.txt`, `-text`, SHA-256 pinned by a test through the workspace `sha2` as a
  dev-dependency; layout checked at compile time), one space between words, a refused passphrase generated again up to
  4 times, then `Rng`; attribution file and licence duty; ADR-011's legal review gains the list. WASM cost +62 KB gzip.
- **D9 (docs)**: `vault_format.md` 1.2.0, `data_model.md` (`client_meta` bound 4,096 and the key rule), IT-19-7, the
  spike record, spec gap IT-19-7 resolved.
- **D10 (decoder tests)**: six gated cases replace the `known_failure_` case; each asserts a typed answer, a render of
  one bare WebP image chunk or `LimitExceeded{..}`, memory within the job's limit plus the guard's 64 MiB slack, a
  restart exactly after a limit failure, `hello` afterwards.
- **N1 postponed**: AZ-4021 (release Caddyfile) no longer depends on AZ-3799; AZ-3799 waits for N1 with AZ-3951 and AZ-3836.

## Code Review Verdict

Per-batch review: `reviews/batch_145_loop1_review.md`. Vault pass FAIL on one High (docs claimed a stuck source is
detected), the sync and decoder pass PASS_WITH_WARNINGS; after one fix round PASS_WITH_WARNINGS (High and the Medium
items fixed, Low items fixed or moved to backlog with reason).

## Decisions

| id | question | outcome |
|----|----------|---------|
| D9, D10, D11, D13 | see OPERATOR_TODO | decided 2026-11-29 by the operator, applied here |
| D15 | Where the encrypted MVP secrets live (this repository is public) | open (OPERATOR_TODO); the second opinion agreed: a private repository on the owner's Forgejo |
| N2 (need) | A second, independent copy of the MVP master key | open (owner only) |

## Test Suite

- CI-parity: PASS on the worker tree: `rust-lint.sh` all 9 steps; whole workspace under llvm-cov nextest 4,479 of 4,479
  passed; coverage 88.61 % overall, all 16 critical paths at or above their floors; `mobile-check-bindings.sh` OK;
  vault, test-clock and http-api test-clock legs green. After the review fixes: `rust-lint.sh` on the final tree,
  `sync-core`/`sync-core-proto`/`mobile_backup` nextest, `scripts/ci/tests/run-script-tests.sh`, vault-core legs native,
  wasm, licences, `scripts/ci/audit.sh` (the lock gained `sha2` under vault-core), clippy and rustfmt on every changed
  Rust file, the six decoder cases 6/6, `scheduler_overhead` 2/2, the supply-chain quick checks (`check-pinning`,
  `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`): all PASS.
- Real stack (core): IT-13-14 PASS. The kept stack was torn down after the batch.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | `/tmp` is a 31 GB tmpfs shared by every session; scratchpad target dirs and an older session's 17 GB folder filled the quota (lost output, linker bus errors, one decoder case failed on EDQUOT) | — | Gotcha `tmp-is-a-shared-tmpfs-with-a-quota.md`; targets under `src/target/` | clear |
| 2 | `decoder-suite.sh` always rebuilds the test image from the shared working tree | — | Backlog `decoder-suite-reuse-test-image` | clear |
| 3 | The 12 MP probe bound (50 ms) and an `/tmp` write failed under load 46 | IT-10-4, IT-10-14 | Backlog `decoder-suite-host-speed-cases` (extended) | clear |
| 4 | The Kotlin binding gate was not in local CI-parity; batches 143-144 left `sync_core.kt` stale | — | `_docs/04_deploy/ci_cd_pipeline.md` § Local pre-push checks (agent) | clear |
| 5 | Worker log lines carry none of 09 §8's fields | 09 §8 | Remediation AZ-4405 | clear |
| 6 | The CC BY attribution has no consumer app screen yet | vault_core_api.md | Backlog `apps-show-third-party-attributions` | clear |
| 7 | The project's own secrets exist once, on the data disk, with no backup | environment_strategy.md:106 | AZ-4403, D15, N2 | unclear (owner) |
| 8 | `check-no-sql-now.sh` failed on `src/server/tests/scheduler_overhead.rs` (5 SQL `now()`), committed in `f9645d3` (AZ-3815, unpushed, so CI never ran it) | coderule, supply-chain | Fixed here: the seed takes the time from `SystemClock`; the quick supply-chain checks join the local pre-push list | clear |

## Commit

`[AZ-3971] [AZ-4008] [AZ-4006] Apply owner decisions D9-D13; lookup check`. Body: one line + `Loop: 1`.

## Next

Batch 146: AZ-4021 (release Caddyfile, unblocked by the N1 postponement), then AZ-3935 (SPA scaffold) and the web
chain; AZ-4405 (worker log fields). AZ-4403 waits for D15.
