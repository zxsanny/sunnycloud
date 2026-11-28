# Remediate: a stale-base 409 `edited_since` names the current revision

**Task**: AZ-4400_remediate_edited_since_current_revision
**Name**: edited_since carries the current revision
**Description**: Carry the current revision id in the 409 `edited_since` problem body as an optional member, read it in `sc_error`'s client parser and map it to sync-core's `EditedSince{current}`, so a stale delete or move names the revision that is current on the server
**Complexity**: 3 points
**Dependencies**: AZ-3828_identity_admin_handlers, AZ-3829_tree_transfer_feed_handlers (both done); the real-server leg of AC-3 is in the suite AZ-3971 committed in batch 142, which closes after this task
**Component**: 11 http_api (with helper `sc_error` and 13 sync_core's wire table)
**Tracker**: AZ-4400
**Epic**: AZ-3644 (E-21)
**Ref**: remediation of AZ-3971 AC-3 (decision D12, batch 142, applied as safe to accept unread)

## Problem

AZ-3971 AC-3 (`_docs/02_tasks/todo/AZ-3971_sync_real_server_suite.md:55`), IT-13-6 (`_docs/02_document/components/13_sync_core/tests.md:71`) and `sync_api.md:94` expect `EditedSince{current: rev2}` after a stale delete. The tree port already returns the current revision with the refusal (`_docs/02_document/contracts/02_tree/tree_service.md:22`; `src/components/02_tree/src/service.rs:331-339`), but the HTTP mapping drops it (`src/components/11_http_api/src/port_error/files.rs:23`: `Self::EditedSince { .. } => business(ErrorCode::EditedSince)`) and the problem body has no member for it (`sync_api.md` open point 2). Measured on the real stack: `current` is always `None` (`src/sync-core/tests/real_stack/tree.rs`, `it_13_6_a_stale_delete_names_the_current_revision`).

## Outcome

- The 409 `edited_since` body carries `current_revision` (UUID) when the refusing operation knows it; every other body is unchanged.
- `ApiError::parse` reads it (a malformed value reads as absent; the parser stays total); `src/sync-core/src/wire_table.rs` maps it to `EditedSince{current}`.
- `problem_details.md`, `sc_error.md` and `sync_api.md` state the member; `sync_api.md` open point 2 is closed with the rule: `current` tells the host what to fetch; a host never re-sends the refused operation with it as the base (AC-8: an edit beats a delete).

## Scope

### Included
- `BusinessParams.current_revision: Option<Uuid>` in `src/shared/error/` (`business.rs`, `problem.rs`, `client.rs`) and its round-trip tests (`tests/problem_body.rs`, `tests/client_parse.rs`).
- The mapping in `src/components/11_http_api/src/port_error/files.rs` and the problem schema (`src/components/11_http_api/src/problem_schema.rs`; `tests/it/errors/schema.rs` fails until it is there); the OpenAPI snapshot and the generated web types (`src/web/openapi/openapi.json`, `src/web/src/lib/api/generated/schema.d.ts`, per `src/web/scripts/gen-api.mjs`).
- `src/sync-core/src/wire_table.rs` and the comment at `src/sync-core/src/error.rs:63`; sync-core cases with the member and with a malformed value.

### Excluded
- Any change to what the tree service decides; any host behaviour that uses `current` (desktop, Android).

## Acceptance Criteria

**AC-1: The refusal names the current revision**
Given a node at rev2 and a delete (or move with a base) sent with base rev1
When the server refuses it
Then the answer is 409 `edited_since` with `current_revision` = rev2, and the client returns `EditedSince{current: Some(rev2)}`

**AC-2: Old shapes still parse**
Given a 409 `edited_since` body without the member, and one with a malformed value
When the client parses each
Then each gives `EditedSince{current: None}` and no other error

**AC-3: The real-server leg passes**
Given the core stack
When `tests/tools/sync-core-suite.sh it_13_6` runs
Then `it_13_6_a_stale_delete_names_the_current_revision` passes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | `sc_error` body round trip with `current_revision` | member written and read back |
| AC-1 | 11 port error mapping of `EditedSince{current}` | 409 body carries the id |
| AC-2 | client parse of the body without the member and with a malformed one | `None`, no error |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-3 | core stack, two clients | IT-13-6 stale delete | `EditedSince{current: rev2}` | IT-13-6 |

## Constraints

- An additive optional member (`problem_details.md:101`: non-breaking); no route, status or code changes.
- The tier-2 error stays allocation-free (`Uuid` is `Copy`, `sc_error.md` invariants).
