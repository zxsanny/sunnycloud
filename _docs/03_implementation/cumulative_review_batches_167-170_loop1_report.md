# Cumulative Review — batches 167 to 170 (loop 1)

**Date**: 2026-12-07
**Range**: `8c95f56..9e7b91b` (batch 167 removal delay and mass-delete stop AZ-4514, batch 168 repair AZ-4515, batch 169 data server routes AZ-4516, batch 170 Data servers admin tab AZ-4530)
**Verdict**: FAIL before fixes (2 High); PASS_WITH_WARNINGS after fixes (one Low left open, notes carried to AZ-4521)

An independent read-only agent read the four batches together and found 2 High, 3 Medium and 5 Low problems. A fix worker checked each one against the code first; all held. Six were fixed with a test that fails on the old code. Three only change what AZ-4521 must do and went into its spec. One planning gap got its own ticket. One Low finding is left open.

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| 1 | High | Bug | `21 copy/repair.rs`, `copy/intake.rs` | After a failed final check, a repair offer could never finish. The kept full-length staged file made the sender's opening probe answer "all staged", and the sender treated that as an error | **Fixed** on both sides. The sender sends an empty piece at `stored_len` and errors only past it. The intake decides again on any piece once the candidate is whole. Tests `after_a_failed_decision_the_opening_piece_of_the_next_pass_repairs_the_file`, `a_sender_told_every_byte_is_staged_asks_for_the_decision_with_an_empty_piece_at_the_end` |
| 2 | High | Spec-Gap | `web admin/DataServerGate.svelte`, `dataServers.ts` | AZ-4530 AC-4: a new key that no data server had confirmed was never shown, and the tab could show a green "confirmed" for an older key | **Fixed**. `KeyringTransfer::loaded_ring` (04, ids only). `KeyDelivery::newest_gate`. Route `GET /api/v1/admin/master-keys/newest/data-server-gate` (admin class). The tab reads it on open and names the missing servers. Additive contract change (`ports.md` 1.6.0, `keyring-transfer.md` 2.1.0), applied because the AC states the behaviour and the backlog note had laid out this design. Tests in 04, 21, 11 and web. The backlog note moved to `done/` |
| 3 | Medium | Bug | `21 copy/intake.rs` | The install and its audit row ran inside the request, so a dropped connection could leave a repair with no `blob_repaired` row | **Fixed**: the decision runs in its own task, which the request awaits. Test `a_request_dropped_while_the_main_server_decides_still_installs_and_audits_the_repair` |
| 4 | Medium | Spec-Gap | `11 services.rs`, no production caller of `with_data_servers` | Until 12 wires the ports, the admin tab shows an error instead of the empty state (AZ-4530 AC-2) | **Comment fixed and spec note in AZ-4521**: the main server always wires `DataServerServices`; only the data server role is optional. The tab errors until AZ-4521 lands |
| 5 | Medium | Spec-Gap | AZ-4530 scope | Live updates of state and last contact were in scope but not built | **Ticket AZ-4554** (parent AZ-4508), to be built with AZ-4520's status view. Backlog note `data-server-live-status-push.md` links it. The tab does not poll |
| 6 | Low | Spec-Gap | `11 registry/data_server/join.rs` | A join body that declares a `Content-Length` over 16 KiB gets the limit layer's 413, counted in `body_limit_exceeded` rather than as a refused join | **Open**: a fix needs a new body class or a per-route hook in the limit layer. The gap is named in `ports.md`'s join row |
| 7 | Low | Maintainability | `11 registry/classes.rs` | OpenAPI advertised `upgrade_required` on data server routes, which the version gate skips | **Fixed**: the `DataServer` class implies only `Forbidden`. Snapshot regenerated. Test `a_data_server_operation_advertises_no_upgrade_required_and_a_worker_operation_does` |
| 8 | Low | Maintainability | `11 registry/data_server/handlers.rs` | A dead function existed only to use an import | **Fixed**: both deleted |
| 9 | Low | Bug (narrow race) | `21 removal/erase.rs` | A copy installing during an account's erasure could lose its owners line | **Spec note in AZ-4521**: this is why the removal step never runs beside a copy step |
| 10 | Low | Performance | `21 removal/mark.rs`, `keeper.rs` | The 24-hour mass-delete window measures scan pace, not deletion time | **Spec note in AZ-4521**: a full removal pass must take well under 24 hours on the real volume, checked in AC-4's timing run |

Details: `cumulative_review_167-170_fix_worker_notes.md`.

## Verification

- Fix worker: `cargo test --locked` sunnycloud-data-server 106 passed, sunnycloud-http-api 543 passed, contracts 8 passed, sunnycloud-blobstore `--test keyring` 39 passed. Clippy `-D warnings` is clean on the four crates. Web: vitest 35/35 on the data server files, OpenAPI drift 4/4, svelte-check 0 errors and 0 warnings, `openapi-drift.mjs` equal.
- CI-parity: PASS. `scripts/ci/rust-lint.sh` (9/9), the quick checks (pinning, licence, no SQL `now()`, DB gates, audit SQL), `src/web/ci/web-ci.sh` (86 files, 1106 tests, svelte-check, build, OpenAPI and client drift, `bun audit`), `cargo test -p sunnycloud-server --features vault` and `--features test-clock`, the `test_hold` leg, and `scripts/ci/check-coverage.sh` (3932 passed, 67 skipped; 90.44 % overall, every critical path at or above 90 %).
- `bun audit` failed on `dev` itself since 2026-12-06: a new high advisory on `cross-spawn` 7.1.0, pulled in by eslint (GHSA-w3gc-668g-rf8f, Windows only). `bun audit fix` moved it to 7.1.1 and `minimatch` to 11.0.10 inside their ranges (`bun.lock` only). This is the red `web` job of the last three `dev` CI runs.
- `rust-test (5)` of the last `dev` run failed once on `pipeline_media_worker::ac79_…` with "Connection reset by peer". The test passed in the local coverage run, and nothing in this range touches the worker routes. It is a candidate flake; watch the next CI run.

## Carried forward

- AZ-4521: wire `DataServerServices` on every main server. `MainKeyDelivery`'s `transfer` must be the loaded 04 `MasterKeyring` (`newest_gate` reads it). The data server's HTTP link passes the empty piece at `stored_len` through, and only `received > stored_len` is an error. Every new test double of `KeyringTransfer` / `KeyDelivery` implements `loaded_ring` / `newest_gate`.
- AZ-4554: live data server status frame.
- AZ-4517 to AZ-4521 stay blocked on owner need N8.
