# Batch AZ-4554 (loop 7, branch loop/7-data-server-live-status): the admin page shows data servers live

Named by ticket, not by number: this loop runs in its own worktree while the main session numbers its batches.

| Ticket | Verdict | Remaining |
|---|---|---|
| AZ-4554 live data server status | built | real-browser check at the smoke step |

## What was built

- **Realtime admin block** (`11_http_api/src/realtime/`): `WatchDataServers` 0x60 and `DataServerRow` 0x70 (`admin_frames.rs`), and the watch itself (`data_servers.rs`): while a socket watches it looks at once and then every 5 s (`RealtimeLimits::data_server_look`), checks the session (4401 when it ended), reads `DataServerEnrolment::list` as `Actor::Admin(principal)` and sends each row that differs from what it sent last. A non-admin is refused by 21 and gets nothing; a failed look is logged and skipped. `session.rs` gives the watch one `select!` branch, as the shared folder has.
- **A role change ends the sessions** (01, owner decision DS-1): `set_role` revokes the account's sessions, not its device tokens, in the caller's transaction, only when the role really changes (`account_repo::set_role` returns whether it did). The CLI `admin promote` and `demote` output says so.
- **Web**: the frames in `lib/realtime` (schemes, decode to the REST item, `rfc3339` of microseconds); `RealtimeClient.watchDataServers(listener)`, sent after `Subscribe` and after each reconnect; the data servers tab applies pushed rows, keeps a row pushed during a REST read, and after the admin's own action asks the server to look at once (REST when the socket is not live). The key gate panel reads again only when a server's state, re-enrolment mark or confirmed keys changed.
- **Contracts**: `11_http_api/realtime.md` 0.5.0 (frames, section, RT-19, vectors), `01_identity/account_admin_and_guard.md` 1.5.0 (the role change invariant and test row).

## Acceptance criteria

| AC | Code | Test |
|---|---|---|
| 1 a change shows without a reload | `data_servers::look`, `DataServersTab.pushed` | `it realtime::data_servers` (timed look), `pipeline_realtime_data_servers` (row of a real server) |
| 2 only changed rows | `data_servers::changed` | `data_servers/tests.rs`, `it realtime::data_servers` (every row, then the changed one; nothing when nothing changed) |
| 3 a pushed row equals the REST item | `encode_data_server_row`, web `decodeServerFrame` | `admin_frames/tests.rs`, `frames.admin.test.ts`, `frames.test.ts` repack (shared vectors, both languages) |
| 4 admins only | `read` → `Refused` | `it realtime::data_servers` (member), `pipeline_realtime_data_servers` (a user's socket gets a pong, no row) |
| 5 a role change signs out | `accounts::set_role`, `read` → 4401 | `01_identity/tests/account_admin.rs` (2 tests), `07_admin/tests/user_update.rs`, `it realtime::data_servers` (4401), `pipeline_realtime_data_servers` (demote → 4401, device token works) |
| 6 reconnect | `RealtimeClient.subscribe` | `client.dataServers.test.ts` |
| 7 the admin's own action | `DataServersTab.refresh`, repeated `Watch 1` looks at once | `client.dataServers.test.ts`, `it realtime::data_servers` |
| 8 nothing without servers | `changed` of an empty list | `data_servers/tests.rs` |
| 9 a failed look keeps the socket | `read` → `Skipped` | `it realtime::data_servers` |
| 10 the gate follows the rows | `gateSignature`, gate `$effect` | `dataServers.test.ts` |

## Checks

Focused runs: `it realtime::data_servers` 8 of 8, realtime lib tests 24 of 24, identity `account_admin` 7 and `account_finalize` 4, `sunnycloud-admin` all green after `user_update` was changed to the new rule, web 1,302 of 1,302 (typecheck and lint clean).

Real stack: `pipeline_realtime_data_servers` (RT-19) 1 of 1 on `sunnycloud serve` and PostgreSQL 18.

CI-parity (before the rebase): `scripts/ci/rust-lint.sh` PASS; `check-pinning.sh`, `check-licence.sh`, `check-no-sql-now.sh`, `check-db-gates.sh`, `check-audit-sql.sh` PASS; `src/web/ci/web-ci.sh` 1,302 of 1,302 tests with one unhandled rejection in `FilesPage.vault.test.ts` that the base commit 10374b0d already has and `origin/dev` has fixed (checked on both). `scripts/ci/check-coverage.sh` **not run: the operator skipped it** ("skip the coverage run, just commit and push", 2026-12-19); CI runs it on push. After the rebase onto `origin/dev`: lint, web and the three feature legs again (result in the commit that follows, or in the loop close).

## Code Review Verdict

PASS_WITH_WARNINGS (`reviews/batch_AZ-4554_loop7_review.md`): two Lows, a repeated `Watch 1` is one list read each (no inbound rate limit, owner decision 7 of `realtime.md`), and an unpackable row closes the socket (cannot be stored).

## Discovered during implementation

- `07_admin/tests/user_update.rs` asserted that a role change revokes nothing; that was the rule DS-1 replaced, so the test now asserts the sessions end and the device token stays.
- The web unit tests need `src/web/wasm/pkg`, built by `bun run build:wasm`, which needs `wasm-bindgen` and `cargo-about`; neither was installed on this host. Both were installed with `scripts/ci/install-tools.sh` (pinned, checksummed).
- packbin's TypeScript `list` takes no field id, so the `flags` after it is anchored at 4 in both languages (the Rust scheme follows the same rule).
