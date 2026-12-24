# Contract: sync_api — `SyncApi`, `HttpSyncClient::connect`, typed errors and the wire-code table

**Component**: 13_sync_core (crate `sync-core`)
**Producer task**: E-23/c07 — `_docs/02_tasks/todo/B09-07_http_sync_client_connect.md` (trait, construction, negotiation, transport); contributors: E-23/c06 typed errors and wire table (`B09-06`), E-23/c08 tree operations (`B09-08`), E-23/c09a `hash_file` (`B09-09`), E-23/c09b `upload` (`B09-10`), E-23/c10 `stage_small`/`batch_commit` (`B09-11`), E-23/c11 `download` (`B09-12`), E-23/c12 feed (`B09-13`), E-23/c13 token lifecycle (`B09-14`), E-23/c14 `cancel`, rate limits, `SyncConfig` (`B09-15`); keys assigned at Step 4
**Consumer tasks**: this batch: E-23/c15, c18a, c18b; other batches: E-24 (14 daemon: device login, uploads, downloads, feed loop, first-sync merge), E-27 (`mobile_backup`: sign-in, refresh, uploads, reinstall rebuild), E-28 through `mobile_backup`; pipelines AZ-3668, AZ-3669, AZ-3670, AZ-3672, AZ-3673, AZ-3674; resolved at Step 4
**Version**: 1.12.0
**Status**: draft
**Last Updated**: 2026-12-23

## Purpose

The typed client API hosts code against. `HttpSyncClient` is its one production implementation; host-side unit tests fake the trait (never 13's own tests). No HTTP type appears in a signature; every wire code becomes a typed error in one table. Operations land task by task; this file is the frozen target shape.

Sources: `components/13_sync_core/description.md` §2, §3, §5, §7, §11; `contracts/11_http_api/server_info.md`, `api_v1_surface.md`, `problem_details.md`, `content_serving_headers.md`; `contracts/shared_error/sc_error.md`; `contracts/03_transfer/upload_service.md`, `commit_service.md`; `contracts/05_sync_feed/change-feed.md`; `canonical-names.md` § Runtime.

## Shape

### Construction and negotiation

`HttpSyncClient::connect(SyncConfig, Arc<dyn CredentialProvider>) -> Result<(HttpSyncClient, ServerInfo), ConnectError>`

`ConnectError` = `InsecureScheme` \| `Unreachable` \| `UpgradeRequired{message, update_url}` \| `ProtocolMismatch{what}` \| `Unauthorized` \| `InvalidConfig{field}` \| `TrustStoreUninitialized` (Android only: `TlsTrustBridge.nativeInit` has not succeeded in this process; checked before any TLS setup, 0 sockets; AZ-3968).

`HttpSyncClient::server_certificates() -> Option<ServerCertificates{host, chain}>`: the DER chain (the server's own certificate first) that the platform verifier accepted in the client's last full TLS handshake, and the name it was checked for; `None` over plain HTTP. A host asks its own trust store about it (`mobile_backup`'s `TrustStore`, AZ-3996).

| Step | Rule |
|---|---|
| 1 | `sync.server_url` parsed by `ServerUrl::parse`; `http://` is `InsecureScheme` with 0 sockets opened unless the build has the compile-time feature `allow-plain-http` (debug builds only) |
| 2 | `GET /api/v1/server-info` (exempt from the version gate) |
| 3 | `block_size != 2 MiB` → `ProtocolMismatch{what: block_size}` |
| 4 | `api_versions` without `v1`, or `min_client_version` above the client's own version → `UpgradeRequired` |
| 5 | every number range-checked; a value outside the accepted range is `ProtocolMismatch` or a documented clamp; lanes = `min(4, max_lanes)`; server limits win over local settings |
| 6 | every later request carries `X-Sunnycloud-Client: <family>/<semver>` (family `desktop`, `android`, `ios`) and `Accept` for `/api/v1`; a 426 anywhere is `UpgradeRequired` with the server text, never retried |

Transport: one HTTP/2 client per `HttpSyncClient`, TLS 1.3 only, ALPN h2, HTTPS only; explicit windows `sync.h2_stream_window` / `sync.h2_conn_window` (8 MiB / 32 MiB start values, tuned by gate S1); keep-alive pings every `sync.keepalive_interval` while idle; system trust store; no redirect followed to another host; release binaries are built without `allow-plain-http`.

`HttpSyncClient::within_share(share) -> HttpSyncClient` is the same connected client (session, limits, pace, `cancel`) for the files of a folder that somebody shares with the person: every session request to `/api/v1/…` goes to `/api/v1/received-shares/{share}/…`. Only the routes that the share has there answer; the change feed and `account` stay with the client it was made from.

`HttpSyncClient::set_pace(bytes_per_second, hash_cpu_share)` changes two limits of a connected client, at once and also for work that is going: the rate of file content in both directions together (0 = no limit, the value after `connect`), and the percent of one core hashing may use (it replaces `sync.hash_cpu_share`). A block is never split: it goes at full speed, and the next one waits until the rate has covered it. Requests without file content never wait.

### `SyncConfig` (typed section `sync`, rows in helper 01's key table; durations from config)

`server_url`, `client_family`, `client_version` (build-injected), `retry_base` 500ms, `retry_max` 30s, `max_attempts_per_block` 8, `connect_timeout` 10s, `request_idle_timeout` 60s, `longpoll_wait` 30s (clamped to `ServerInfo.longpoll_max_wait`), `longpoll_client_margin` 10s, `h2_stream_window` 8 MiB, `h2_conn_window` 32 MiB, `keepalive_interval` 20s, `hash_cpu_share` (desktop 0.25 of a core), `hash_checkpoint_blocks` 32, `batch_max_bytes_in_flight` 64 MiB. Environment names `SUNNYCLOUD_SYNC_<KEY>`.

No lane key: the upload lane count is negotiated only, `min(4, ServerInfo.max_lanes, UploadSession.lane_limit)` (4 at the server defaults); G-03-1 (AZ-3731, AZ-3953) adds no client in-flight cap. Worst-case resume re-send is 16 MiB (AC-3).

### Operations (`SyncApi`, async)

| Operation | Route(s) (`api_v1_surface.md`) | Output | Typed errors beyond the common set | Contributor |
|---|---|---|---|---|
| `hash_file(source, resume?, progress)` | none | `HashedFile{block_hashes, file_hash}` | `SourceChanged`, `Io` | c09a |
| `lookup_revisions(hashes)` | `POST /api/v1/revisions:lookup`, chunks of 1000 | `[RevisionRef]` with `client_meta` (reinstall rebuild only); one hash may name several live files | `ProtocolViolation{detail}`: an answer item whose `content_hash` the chunk did not ask for, a `revision_id` repeated within one answer, or one `revision_id` named for two hashes across chunks | c08 |
| `get_revision(id)`, `root_node()` | `GET /api/v1/revisions/{id}`, `GET /api/v1/nodes/root` | `RevisionView`; `NodeView` | `NotFound` | c08 |
| `list_children(node, page)` | `GET /api/v1/nodes/{id}/children` | `ListingPage` (files carry `content_hash`) | `NotFound`, `NotAFolder` | c08 |
| `create_folder`, `move_node`, `delete_node` | `POST /api/v1/nodes`, `PATCH /api/v1/nodes/{id}`, `DELETE /api/v1/nodes/{id}?base_revision=` | `NodeView` / `()` | `NameConflict`, `InvalidName`, `Cycle`, `ParentNotFound`, `ParentGone`, `NotAFolder`, `EditedSince{current}` (delete of a file only); `move_node` sends no base revision | c08 |
| `upload(request, checkpoints, progress)` | `POST /api/v1/uploads`, `GET /api/v1/uploads/{id}`, `PUT /api/v1/uploads/{id}/blocks/{index}` (`X-Blake3`, 204), `POST /api/v1/commits` | `CommitOutcome` | `QuotaExceeded`, `SizeTooLarge`, `SessionCapReached`, `FreeSpaceFloor`, `InvalidName`, `NotAFolder`, `ParentNotFound`, `ParentGone`, `BlocklistMismatch`, `SourceChanged`, `Io` | c09b |
| `stage_small(staged_key, bytes, hash)` | `PUT /api/v1/staged-uploads/{staged_key}` (`X-Blake3`) | `Staged{staged_key, size}` | `QuotaExceeded`, `StagedCapReached`, `FreeSpaceFloor` | c10 |
| `batch_commit(BatchCommit)` | `POST /api/v1/commits:batch` | `BatchResult` (stored response on a repeated id) | `BatchTooLarge`, `CommitIdReused` | c10 |
| `download(revision, sink, resume_from)` | `GET /api/v1/revisions/{id}/content` with `Range` | `Verified{file_hash, mtime_ns?}` | `HashMismatch{block}`, `NotFound`, `BlobUnavailable`, `Io` | c11 |
| `poll_changes(cursor, wait, limit)`, `head_cursor()` | `GET /api/v1/changes?cursor=&wait=&limit=`, `GET /api/v1/changes/head` | `ChangePage` or `ResyncRequired{reason}`; `Cursor` | `ProtocolViolation{detail}` | c12 |
| `device_grant_request`, `device_grant_poll` | `POST /api/v1/device-grants`, `POST /api/v1/device-tokens` | `DeviceAuthorization`; `DevicePoll` | none | c13 |
| `exchange_mobile_code(code, code_verifier)` | `POST /api/v1/auth/mobile-code-exchanges` | `SessionTokens` | `InvalidCode` (the server's 400 `invalid_request` naming the field `code`; read by the route before the wire table, AZ-4238) | c13 |
| `refresh()` | `POST /api/v1/auth/refresh-tokens` | `SessionTokens` | `Unauthorized` | c13 |
| `sign_out()` | `DELETE /api/v1/sessions/current` for a session, `DELETE /api/v1/devices/me` for a device token | `()` | none | c13 |
| `cancel()` | none | every in-flight operation ends with `Cancelled` within 1 s; nothing is sent afterwards | none | c14 |

Common errors on every operation: `Transport`, `Cancelled`, `UpgradeRequired`, `Unauthorized`, `CredentialUnavailable` (the host's credential could not be read; nothing was sent, AZ-4231), `RateLimited{retry_after}`, `AccountNotActive`, `Unexpected{code, request_id}`. `DeviceGrantRefused` is internal: the device poll answers it as an outcome.

### Lost-commit recovery (`upload`, decided 2026-11-13, AZ-3949; server rule `contracts/03_transfer/upload_service.md` § `NothingToSend` rule)

Trigger: the checkpoint is `Committing` and the commit answer was not received (transport error, timeout, process kill) or the commit answered `upload_session_gone` (410). The client calls `start_upload` once with the identical request (parent, name, `declared_size`, `client_key`, `content_hash`, `base_revision`); it never retries with another name or key.

| `start_upload` answer | `upload` result |
|---|---|
| `NothingToSend{revision}` (live file at the name or the base node with the same hash, or a session of this `client_key` committed within `upload_session_ttl`) | `CommitOutcome::NothingToSend{revision}`, 0 block bytes, checkpoint cleared. A brand-new file whose response was lost ends with 1 revision and no conflict copy (IT-13-16 B, C) |
| `Started` with the stored `upload_id` (the commit never applied) | send `need_blocks`, commit again; result = the commit's answer (`Published`, or `ConflictCopy{node, revision, copy}` with `copy == node` for a taken name) |
| `Started` with another `upload_id` (only once the key's commit is older than `upload_session_ttl`) | continues with that session |
| typed error (`ParentNotFound`, `NotAFolder`, `QuotaExceeded`, `FreeSpaceFloor`, `SessionCapReached`) | returned; checkpoint kept |

A session left open when `NothingToSend` answers a commit that never applied is settled by the server reaper (`upload_session_ttl`); the client sends no abort. The committed-key answer is 03's (owner decision 2026-11-13, option a; E-14 tasks AZ-3734 and AZ-3738).

### Wire-code table (the only place wire codes become typed errors; E-23/c06)

| Wire code (status, `sc_error`) | Typed | Caller action |
|---|---|---|
| `staged_cap_reached` (409) | `StagedCapReached` | commit what is staged, then stage again |
| `commit_id_reused` (422) | `CommitIdReused` | drop the batch, build a new one with a new id |
| `batch_too_large` (422 for more entries than `batch_max_entries`; a body over the 4 MiB `Batch` class is a separate 413 from the HTTP layer; resolved 2026-11-07) | `BatchTooLarge` | a bug: the executor already chunks |
| `size_too_large` (413) | `SizeTooLarge` | permanent for this file |
| `account_not_active` (403) | `AccountNotActive` | stop all work |
| `blocklist_mismatch` (422) | `BlocklistMismatch` | planner `RestartSession` after re-hashing |
| `parent_not_found` (404), `parent_deleted` (410) | `ParentNotFound`, `ParentGone` | re-list the parent |
| `not_a_folder` (422) | `NotAFolder` | re-list |
| `quota_exceeded` (507), `free_space_floor` (507) | `QuotaExceeded`, `FreeSpaceFloor` | pause with a visible message |
| `resync_required` (410, `reason`), `invalid_cursor` (422, feed only) | `ResyncRequired{reason}`, `ResyncRequired{InvalidCursor}` | head cursor first, then listing |
| `block_conflict` (409) | planner `BlockConflict{retry_after?}` | planner rules |
| `block_hash_mismatch` (422) | planner `HashRejected` | resend the block |
| `upload_session_gone` (410) | planner `SessionGone`; at commit, lost-commit recovery | restart with the same `client_key` |
| `need_blocks` (409, `need_blocks`) | planner `NeedBlocks{list}` | send the listed blocks, commit again |
| `name_conflict` (409), `edited_since` (409, `current_revision`), `cycle` (409), `invalid_name` (422) | `NameConflict`, `EditedSince{current}` (`current` from `current_revision`; `None` when absent or malformed), `Cycle`, `InvalidName` | host decides; `current` is only a hint of what to fetch: a host never re-sends the refused operation with it as the base (AC-8: an edit beats a delete) |
| `session_cap_exceeded` (409) | `SessionCapReached` | wait for an open session to finish |
| `not_found` (404), `content_unavailable` (404) | `NotFound`, `BlobUnavailable` | |
| `unauthenticated` (401) | refresh path (session) or `Unauthorized` (device token) | token lifecycle |
| `rate_limited` (429, `Retry-After`), `overloaded` (503, `Retry-After`) | `RateLimited{retry_after}` | next attempt not before `retry_after`; without `Retry-After`, the caller's own backoff. `overloaded` is refused before the body is read (writes under way per person, AZ-4704; a busy block lane), so a write is re-sent unchanged |
| `upgrade_required` (426) | `UpgradeRequired{message, update_url}` | show the server text, no retry |
| any other code | `Unexpected{code, request_id}` | report |

## Invariants

- Exactly one mapping table; no operation turns a status or code into an error elsewhere.
- A block counts as done only on the server's 204; any other status, a reset or a body after a non-204 leaves it needed (AC-38, AC-68 client share).
- Stored `client_key` and batch `commit_id` are reused on every retry; a lost commit response is recovered by `start_upload` with the same key (`NothingToSend`), never by a new name (AC-78 contribution, ADR-005).
- `HttpSyncClient::resume_batches(store, sink)` sends every saved batch again with its id and entries unchanged and reads no file. Members the server does not have are reported as `upload_session_gone`; the host uploads them again in a new batch.
- Mutations carry the caller's `base_revision` (upload of an existing file, delete of a file); `move_node` carries none (AC-8, AC-70).
- The core never persists anything and never stores the feed cursor; hosts persist after applying.
- Tokens are absent from logs, error text and URLs; requests never go to a host other than `sync.server_url`.
- Memory per operation is bounded: at most `min(4, lanes)` block buffers of 2 MiB plus hash state; no whole-file buffer (AC-52).

## Non-Goals

- Not covered: protocol DTOs and pure rules (`sync_core_proto.md`), host traits (`host_traits.md`), FFI shapes (`uniffi_surface.md`), the WASM subset (`wasm_exports.md`).
- Not covered: reconcile/merge (14), the backup run (17), token storage (hosts), any server behaviour.

## Versioning Rules

- **Breaking**: an operation removed or its signature changed, a typed error removed or renamed, a wire-table row changed to another typed error.
- **Non-breaking**: a new operation, a new typed error for a new wire code (unknown codes already map to `Unexpected`).

## Test Cases

| Case | Input | Expected | Notes |
|---|---|---|---|
| negotiate | `block_size` 1 MiB; `min_client_version` above; `api_versions` without v1; `max_lanes` 2 and 16 | `ProtocolMismatch`; `UpgradeRequired`; `UpgradeRequired`; lanes 2 and 4 | IT-13-13 |
| plain-http | `http://` URL in a release-profile build | `InsecureScheme`, 0 sockets | IT-13-13, ST-13-1 |
| version-header | every request of a session | all but `server-info` carry `X-Sunnycloud-Client` | IT-13-13 |
| wire-table | every row above, plus `weird_code` with request id `r-1` | the row's typed error; `Unexpected{code: "weird_code", request_id: "r-1"}` | IT-13-13 |
| ack-204 | block PUT answered 200 with body, 202, 500, reset | block stays needed and is re-sent | IT-13-15 |
| cancel | 3 uploads in flight, `cancel()` | all `Cancelled` within 1 s, nothing sent after | IT-13-18 |
| lost-commit | commit response dropped once: (A) base revision set, (B) brand-new file, (C) name taken at commit | `NothingToSend{revision}`, 1 revision, 0 block bytes re-sent, no second file | IT-13-16 (A), (B), (C) |
| rate-limit | 429 `Retry-After: 3` | next attempt not before 3 s, jitter under 1 s | IT-13-19 |
| overloaded | folder create answered 503 `overloaded` `Retry-After: 1`, then 201; the same without `Retry-After` | re-sent after 1 to 2 s and created, no warning logged; re-sent after the policy's base backoff | `request_retry.rs` (AZ-4716) |

## Open points

1. `ApiError::parse` (`sc_error`) turns an unknown code into `internal`; IT-13-13 expects `Unexpected{code: "weird_code", ...}` with the raw code kept. E-23/c06 needs the raw code from the parser (E-02 owner).
2. Resolved 2026-11-28 (AZ-4400, decision D12): the 409 `edited_since` body carries the optional `current_revision` (`problem_details.md` 1.0.7, `sc_error` `BusinessParams.current_revision`); the wire table maps it to `EditedSince{current}`. `current` tells the host what to fetch; a host never re-sends the refused operation with it as the base (AC-8: an edit beats a delete).
3. `InvalidCode` (reused or expired mobile code) has no `sc_error` row; until E-15 adds one, the server answers 400 `invalid_request` naming the field `code` and sync-core reads that answer on the code exchange only (AZ-4238, 2026-11-12). The RFC 8628 device-poll answers (`authorization_pending`, `slow_down`, `access_denied`, `expired_token`) have no rows in the `sc_error` table yet (`sc_error.md` open point 1); E-15 adds them.
4. Answered: a session signs out with `DELETE /api/v1/sessions/current`, a device token with `DELETE /api/v1/devices/me`.
5. Handling of 500 and 503 outside block PUTs (retry with backoff, or surfaced) is not stated; IT-13-15 covers block PUTs only. Answered for 503 `overloaded` (AZ-4716, 2026-12-19): a wait, as 429 (row above). Other 500 and 503 codes stay `Unexpected`.
6. Gate S1 may require a second HTTP/2 connection (13 risk 1); the decision is E-23/c02's and would add a config key.
7. Resolved 2026-11-11 (G-03-3, `contracts/03_transfer/commit_service.md` 1.1.0): `Committed` without `conflict_copy` is `Published`; with one it is `ConflictCopy{node, copy}`, where `copy == node` means the file itself carries the conflict-copy name; commit never answers `EditedSince` or `name_conflict`. Lost-commit recovery: § Lost-commit recovery (AZ-3949, 2026-11-13).
8. Resolved 2026-11-13 (AZ-3962): the `upload` error list drops `NameConflict` and `EditedSince` (commit never answers them; the variants stay for tree operations) and adds `NotAFolder` and `Io`.
9. `upload`, `upload_small` and `account` (`GET /api/v1/accounts/me` -> `AccountView{display_name, root_node_id, quota{effective_limit, used}}`, AZ-3999) are inherent methods of `HttpSyncClient`, not `SyncApi` trait methods (moving them needs every `SyncApi` test double to implement them); `HashedFile` carries no source identity, so the before-commit check compares with the identity read when `upload` starts, plus the per-block hash check; a checkpoint-store failure is logged and the upload continues (no `SyncError::Store`); `CommitOutcome::ConflictCopy` has no revision field, so the host cannot read the new revision id from it (AZ-3962, 2026-11-13).

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B09) |
| 1.1.0 | 2026-11-13 | Lost-commit recovery rule per `start_upload` answer (owner: committed-key answer, option a); open point 7 resolved (G-03-3); open point 8; no lane key in `SyncConfig` (G-03-1) | AZ-3949, AZ-3953 |
| 1.2.0 | 2026-11-13 | `upload`: `UploadRequest.local_key`, key reuse rule, error list without `NameConflict`/`EditedSince` (open point 8 closed); open point 9 | AZ-3962 |
| 1.3.0 | 2026-11-13 | `ConnectError::TrustStoreUninitialized` (Android init not run) and the existing `InvalidConfig{field}` listed | AZ-3968 |
| 1.4.0 | 2026-11-28 | `EditedSince{current}` filled from the body's `current_revision`; the hint-only rule; open point 2 closed | AZ-4400 |
| 1.5.0 | 2026-11-29 | `lookup_revisions` returns `RevisionRef` without `size` (D11) and refuses an answer outside its request with `ProtocolViolation{detail}` (backlog `sync-lookup-answer-membership-check`) | AZ-3971 (batch 145) |
| 1.6.0 | 2026-12-10 | `UploadRequest.client_mtime` and `BatchEntry.client_mtime` go out with `POST /commits` and `POST /commits:batch`, never with `POST /uploads`; `Verified.mtime_ns` is the revision's `client_mtime`, absent when no local file can carry it (D24); `ConflictCopy` carries the revision (D22) | AZ-4610 |
| 1.7.0 | 2026-12-10 | `resume_batches` takes no file resolver and returns nothing: a saved batch is never shortened or staged again under its id | AZ-4611 |
| 1.8.0 | 2026-12-11 | `HttpSyncClient::set_pace`: a bandwidth limit and the hashing share, both for a connected client | AZ-3917 |
| 1.9.0 | 2026-12-11 | `server_certificates()`: what the server showed in the last full handshake | AZ-3996 |
| 1.10.0 | 2026-12-19 | 503 `overloaded` maps to `RateLimited{retry_after}` and is retried after `Retry-After` like a 429; open point 5 answered for it | AZ-4716 |
| 1.11.0 | 2026-12-23 | `HttpSyncClient::within_share`: the files of a shared folder (additive) | AZ-4783 |
| 1.12.0 | 2026-12-24 | `download` asks for up to 4 blocks of a file at the same time; the sink still gets them in order, and a resume still continues at the first missing block | loop 39 |
