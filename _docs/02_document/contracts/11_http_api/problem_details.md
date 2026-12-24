# Contract: problem_details — `/api/v1` error responses (`application/problem+json`)

**Component**: 11_http_api
**Producer task**: E-21/c09 — `_docs/02_tasks/todo/B07-09_error_mapper.md` (statuses for `need_blocks`/`edited_since`/`batch_too_large` decided 2026-11-07, spike E-21/c02); keys assigned at Step 4
**Consumer tasks**: E-23/c06 (typed error model and wire-code mapping), E-23/c07 (426 handling), E-26/c06 (SPA error mapping), E-20/c03 (`WorkerApi` status mapping), E-24 and E-27 through `sync-core`/`mobile_backup`, E-31 consumer framework; every E-21 handler task (c04..c17) produces errors through it; resolved at Step 4
**Version**: 1.0.9
**Status**: draft (G-11-1 and batch-too-large decided 2026-11-07)
**Last Updated**: 2026-12-16

## Purpose

One error shape for every non-2xx answer of the public and internal listeners, so clients parse every failure the same way (`sc_error::ApiError::parse`). The status of each code comes from the single table in `sc_error` (`../shared_error/sc_error.md`); 11 is the only place that turns a `DomainError` into HTTP and never picks a status of its own beyond that table.

Sources: `components/11_http_api/description.md` §6; `common-helpers/02_helper_error.md`; `contracts/shared_error/sc_error.md`; component specs 01, 02, 03, 05, 06, 07, 08 (their error rows).

## Shape

### Body (`Content-Type: application/problem+json`)

| Field | Type | Required | Description | Constraints |
|-------|------|----------|-------------|-------------|
| `type` | string | yes | `urn:sunnycloud:error:<code>` | |
| `title` | string | yes | short constant text per code | never contains request data |
| `status` | integer | yes | equal to the HTTP status | |
| `code` | string | yes | stable snake_case code from `sc_error` | unknown codes are parsed as `internal` by clients |
| `detail` | string | no | safe text only | never SQL, paths, keys, tokens, names or share URLs |
| `request_id` | string | yes | UUIDv7, equal to the `X-Request-Id` header | |
| `retry_after` | integer (seconds) | with 429 and 503 | equal to the `Retry-After` header | |
| `need_blocks` | array of integers | with `need_blocks` | missing block indexes | |
| `reason` | string | with `resync_required` | `epoch_changed`, `below_purge_horizon`, `cursor_ahead` | |
| `min_version`, `update_url` | string | with `upgrade_required` | see `server_info.md` | |
| `current_revision` | string (UUID) | with `edited_since` when the refusing operation knows it (today: a delete of a file from a stale base) | the revision that is current on the server | a hint of what to fetch: a client never re-sends the refused operation with it as the base (AC-8: an edit beats a delete); a client reads a malformed value as absent |

### Headers on every error

`X-Request-Id`, `X-Content-Type-Options: nosniff`, `Cache-Control: no-store`, the security headers of `api_v1_surface.md`; `Retry-After` (seconds) on 429 and 503.

### Status by tier

| Tier (`sc_error`) | Status |
|-------------------|--------|
| Validation (`invalid_request`, field problems) | 400 |
| Business (`BusinessError` with a code) | the code's row in the `sc_error` status table (400, 401, 403, 404, 409, 410, 413, 416, 422, 426, 429, 503, 507) |
| Unexpected | 500 `internal`, opaque body (no `detail`); logged once at ERROR with the full chain and the request id |

### Rules fixed by component specs (mapped here, decided by the owners)

| Case | Answer | Owner |
|------|--------|-------|
| missing, foreign, expired or revoked id or share | 404 `not_found`, byte-identical apart from `request_id` | 02, 03, 06 (AC-12, AC-59) |
| missing blob file | 404 `content_unavailable`, never 5xx | 03, 04 (AC-73) |
| file on lent computers only, none of them on | 404 `content_unavailable` with `reason` = `holders_offline`; one code, because desktop programs stop on one they do not know | 03, 04 (AZ-4749) |
| quota exceeded | 507 `quota_exceeded`, nothing reserved | 07a |
| last admin | 409 `last_admin` | 07 (G-11-5) |
| password-protected share without grant, or a wrong password | 401 `password_required`, no file name, size or type in the body | 06 (G-9) |
| non-admin on an admin route | 403 `forbidden` | 07, 11 (G-S6) |
| `resync_required` | 410 with `reason` | 05 |
| block PUT without `Content-Length` | 411 | 11 |
| declared body over the route class (including a `POST /commits:batch` body over the 4 MiB `Batch` class) | 413 `size_too_large` | 11 |
| `need_blocks`, `edited_since` | 409 (412 is reserved for `If-Match` header preconditions); `edited_since` carries `current_revision` from the tree port's `EditedSince{current_revision}` (AZ-4400) | 03, 02 (G-11-1) |
| restoring a version of a file that somebody has open for editing | 409 `file_in_use` | 11, 22 (AZ-4793) |
| v1.2: an upload start, commit or batch entry of a file in a vault above `max_vault_file_bytes` | 413 `vault_file_too_large` (owner decision 2026-11-14) | 03, 20 (E-30/c01) |
| v1.2: a readable name or a file without its envelope for an entry of a vault | 422 `vault_entry_not_encrypted` | 02, 03 (AZ-4662) |
| v1.2: a move into, out of or between vaults | 409 `vault_boundary` | 02, 20 (E-30/c01) |
| v1.2: a share of a file in a vault or of a vault root | 422 `target_not_shareable` | 06, 20 (E-30/c01) |
| more entries than `batch_max_entries` | 422 `batch_too_large`, produced by the commit service, not by this layer | 03 |
| client below the minimum version | 426 `upgrade_required` | 11 |
| worker route with no credential, a user or device credential, or a wrong secret | 403 `forbidden`, one body for every cause | 08, 11 (AC-79) |
| worker call of a job the worker does not hold | 409 `lease_lost` | 08 |
| worker input or output of a collected or foreign revision | 404 `revision_obsolete` | 08 |
| worker output over the cap of its kind | 413 `output_too_large` from 08; a declared length over the `WorkerOutput` cap is 413 `size_too_large` from 11 | 08, 11 |
| worker output the sniffer rejects, or a kind the job does not produce (an unknown `{kind}` included) | 422 `output_type_rejected`, 422 `output_kind_rejected` | 08, 11 |
| worker output without `Content-Length` | 411 `length_required` | 11 |
| a device token on an owner share route | 403 `forbidden` | 06, 11 (AC-57) |
| thumbnail or transcode not yet produced / never produced | 404 `thumbnail_not_ready` / 404 `thumbnail_unavailable` | 08 |
| a Google Drive import route on a server without the Google client files | 404 `feature_off` | 01, 03, 11 (AZ-4722, AZ-4723) |
| a Google Drive run started while one is planning, running or paused, or an action its state does not allow | 409 `import_state_conflict` | 03, 11 (AZ-4723) |
| a Google Drive run started after Google refused the stored token | 409 `reconnect_needed` | 03, 11 (AZ-4723) |
| `thumbnail-states` with more than 1,000 hashes | 422 `batch_too_large` | 08, 11 |
| worker call without `X-Worker-Id`, a `job_id` that is not a UUID, a malformed worker body or header | 400 `invalid_request` | 11 |
| tree, transfer or feed request that does not bind (an id that is not a UUID, an unknown or mistyped body member, a number or percent escape that is malformed, a missing or malformed `X-Blake3`, a missing `cursor`, a content hash that is not 64 hex digits) | 400 `invalid_request` with the field, before any port call | 11 |
| feed `cursor` that is not `E.S` (two unsigned decimal numbers joined by a dot) | 422 `invalid_cursor`, the code of the port's `BadCursor`; the port is not called | 05, 11 |
| staged PUT with no `Content-Length` and a body of unknown length | 411 `length_required` | 11 |
| feed hold cap (`TooManyHolds`) | 429 `rate_limited` with `Retry-After` | 05, 11 (G-05-2) |
| device-grant poll not yet approved, polled too fast, denied, expired (`AuthorizationPending`, `SlowDown`, `AccessDenied`, `ExpiredToken`) | 400 with `code` `authorization_pending`, `slow_down`, `access_denied`, `expired_token`; the body is the problem body with `type` `urn:sunnycloud:error:<code>`, `title` the code's words and an extra `error` member equal to `code` (RFC 8628 section 3.5); not in the `sc_error` table (Open point 3) | 01, 11 |
| mobile code exchange with a code that is single-use spent, PKCE-mismatched or expired (`InvalidCode`) | 400 `invalid_request`, field `code`, problem `invalid`; no `sc_error` row yet | 01, 11 |
| provider callback refusals the browser must see (`UntrustedState`, `TrustedFailure`, `InvitationRequired`) | not a problem body: 302 to the SPA error route (`api_v1_surface.md`, Identity routes) | 01, 11 |
| device token on a session-only identity or account route (sessions, devices by id, device grants, link attempts, account deletion) | 403 `forbidden` | 01, 07, 11 (AC-57) |
| `LastAdmin` on an admin update or the account deletion request | 409 `last_admin` | 07 |
| unknown target of an admin update, quota or invite revocation | 404 `not_found` | 07 |

## Invariants

- Every error answer has the body above and its `status` equals the HTTP status.
- `request_id` in the body, the `X-Request-Id` header and the log line are one value.
- A tier-3 error never reveals its source; the client sees the same opaque body for every unexpected failure.
- An error after response headers were sent aborts the stream (RST_STREAM on HTTP/2, connection close on HTTP/1.1); it never ends as a clean shorter body.
- Business code never chooses a status; adding a code means adding its `sc_error` row first.

## Non-Goals

- Not covered: the code list and status table themselves (`sc_error`, E-02); per-operation outcome enums (component contracts).
- Not covered: the status and body of the RFC 8628 poll answers beyond the row above (the `sc_error` table has no rows for them).

## Versioning Rules

- **Breaking**: a field removed or renamed, a code's status changed, `type` format changed.
- **Non-breaking**: a new code with its status row, a new optional extra field.

## Test Cases

| Case | Input | Expected | Notes |
|------|-------|----------|-------|
| per-kind | one stub error per tier and code family | status per table; body fields as above | IT-11-1 |
| rate-limited | `RateLimited{retry_after: 17}` | 429, `Retry-After: 17`, `retry_after: 17` | IT-11-15, AC-20 |
| opaque-500 | `Unexpected` with SQL, a path and a marker in the chain | 500 without them; one ERROR line with the chain and the same `request_id` | IT-11-2 |
| quota | `quota_exceeded` | 507 | AC-39 |
| edited-since | `EditedSince{current_revision: r2}` from a stale delete | 409 `edited_since` with `current_revision: r2`; every other body has no such member | IT-11-1, IT-13-6 |
| uniform-404 | foreign id versus random id | identical bodies apart from `request_id` | NFT-SEC-13 |
| stream-abort | stream error after 3 MiB of 10 MiB | h2 RST_STREAM; h1 close before `Content-Length` | IT-11-20 |

## Open points

1. G-11-1: closed 2026-11-07 (owner decision): `need_blocks` and `edited_since` are both 409, as in helper 02, 02 and 03; 412 is for `If-Match` header preconditions, which these are not.
2. Batch too large: closed 2026-11-07 (owner decision): `batch_too_large` is 422 for more entries than `batch_max_entries`; a body over the 4 MiB `Batch` class is a separate 413 from the HTTP layer (`size_too_large` family). F5, FT-N-48 and pipeline AZ-3656 follow (413 became 422 for too many entries).
3. Codes used by owners but missing from helper 02's table: 08 `lease_lost` (409), `revision_obsolete` (404), `thumbnail_not_ready`, `thumbnail_unavailable` (404), output too large (413), type or kind rejected (422) (all of 08's are in the `sc_error` table now and mapped by `PortError for WorkerJobError`); 01 RFC 8628 poll codes (`authorization_pending`, `slow_down`, `access_denied`, `expired_token`): their status and body shape are not stated by 01, so 11 answers 400 with the problem body carrying those words as `code` and as the RFC's `error` member (E-21/c12, narrowest reading; `sc_error::ApiError::parse` reads an unknown code as `internal`, so E-02 should add the four rows and 11 then drops its own body), and the invalid mobile code, the missing-invite and the identity-taken variants of `SignInError` still have no row (11 maps `InvalidCode` to 400 `invalid_request` itself); 20's 412 and 428 (v1.2). Each owning epic adds its rows (`sc_error` minor version).
4. `Retry-After` value on a 503 whose error carries no `retry_after` is not specified.
5. Helper 02 still shows the body field as `correlation_id`; this contract uses `request_id` (E-02 decision).

## Change Log

| Version | Date | Change | Author |
|---------|------|--------|--------|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B07) |
| 1.0.1 | 2026-11-07 | Closed open points 1 and 2: `need_blocks`, `edited_since` 409; `batch_too_large` 422, body over `Batch` class 413 | AZ-3800 |
| 1.0.2 | 2026-11-11 | Worker route answers (403, 409, 404, 413, 422, 411, 400) added to the fixed rules; open point 3 notes the 08 codes exist in `sc_error` | AZ-3831 |
| 1.0.3 | 2026-11-11 | Share and media answers (403 for a device on owner share routes, the two thumbnail 404 codes, 422 for `thumbnail-states`; the password row names the wrong password) added to the fixed rules | AZ-3830 |
| 1.0.4 | 2026-11-11 | Tree, transfer and feed answers (400 for a request that does not bind, 422 `invalid_cursor` for a cursor that is not `E.S`, 411 for a staged PUT of unknown length, the hold cap) added to the fixed rules | AZ-3829 |
| 1.0.5 | 2026-11-11 | Identity, account and admin answers added to the fixed rules: the four RFC 8628 poll codes (400, own `code` and `error`), an invalid mobile code (400), the callback redirects, 403 for a device token on session-only routes, `last_admin` 409, unknown admin targets 404; open point 3 narrowed | AZ-3828 |
| 1.0.6 | 2026-11-14 | v1.2 vault answers: 413 `vault_file_too_large`, 409 `vault_boundary` (new `sc_error` codes), 422 `target_not_shareable` for vault files | AZ-3927 |
| 1.0.7 | 2026-11-28 | Optional `current_revision` (UUID) on 409 `edited_since`: the server's current revision, a hint only (decision D12) | AZ-4400 |
| 1.0.8 | 2026-12-16 | v1.2: 422 `vault_entry_not_encrypted` (new `sc_error` code) | AZ-4662 |
| 1.0.9 | 2026-12-24 | 409 `file_in_use` (new `sc_error` code) | AZ-4793 |
