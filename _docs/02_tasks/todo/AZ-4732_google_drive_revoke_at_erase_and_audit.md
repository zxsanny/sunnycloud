---
kind: queue-item
order: 557
source: feature assessment loop 10 gaps G2 and G3, decisions D19 and D20 answered A (owner, 2026-12-20, OPERATOR_TODO D59, D60)
origin: operator
severity: medium
depends_on: [AZ-4722]
status: todo
tracker: AZ-4732
epic: AZ-4721
created: 2026-12-20
loop: 10
branch: dev
---
# AZ-4732 Google Drive connection: revoke at account erase, and audit events

**Component**: contracts, 01 identity, 07 admin, 12 server wiring
**Complexity**: 3 points

## Problem
1. Erasing an account deletes its Google Drive token with the account's other rows
   (`01_identity/src/account_repo.rs` `DELETE_OWNED`, inside the purger's claim transaction) and asks Google nothing.
   The grant stays listed in the person's Google account, and database copies taken earlier keep the sealed token,
   which with the master key and the client secret is a working read credential to the whole Drive.
2. Connecting, reconnecting and disconnecting Google Drive write only INFO log lines, with no acting session. Identity
   writes its other security events (provider linked, sessions revoked) to the audit log.

## Outcome
1. **Revoke at erase (D19 A)**: on the purger's first pass over a `deleting` account, outside its claim transaction,
   a small 01 port deletes the account's Drive connection (only while the account is `deleting`) and asks Google to
   revoke the token within `provider_timeout`, as Disconnect does. A failed revoke is logged at WARN and the erase goes
   on; the delete in `DELETE_OWNED` at finalize stays as the backstop.
2. **Audit (D20 A)**: two mandatory events written like "provider linked", with `record_in` in the transaction that
   saves or deletes the connection: "google drive connected" (a new or renewed connection) and "google drive
   disconnected". Ids and codes only: the account and the acting session; no Google address, no token. No event per
   token use or for "reconnect needed". An erase's revoke writes no extra event (the erase has its own).

## Acceptance checks
Unit tests of core logic only (owner, 2026-12-02), against the real PostgreSQL where the code under test is a repo:
1. Given a `deleting` account with a Drive connection, when the purger's first pass runs, then the connection row is
   gone and the provider was asked to revoke once; given an active account, the port deletes nothing and asks nothing.
2. A failed or timed-out revoke leaves the row deleted, logs a warning, and the erase walk goes on.
3. Connect writes one "google drive connected" event, disconnect one "google drive disconnected", each with the
   account and session ids only; a failing audit insert fails the connect or disconnect and leaves the connection as
   it was.

## Code sections
- contracts: a `DriveConnectionPurge` port (or a method on the existing 01 port) for the erase, and its minor version
  in the purger contract.
- 01 `drive.rs`, `drive_repo.rs` (the guarded delete, the two `record_in` calls), `audit_events.rs` (two builders).
- 07 `deletion_purger.rs` (the first-pass call, outside `purge_step`'s claim transaction).
- 12 the server wiring of the port.
- Docs: `_docs/02_document/` identity audit event list, the purger contract change log.

## Constraints
- No schema, wire or client change. One outbound call per erased account that has a connection, bounded by
  `provider_timeout` (10 s) against the 15-minute erase deadline.
- The revoke never runs inside an open database transaction.

## Excluded
- An admin reset leaving a Drive connection in place (raised by the D20 second opinion): a separate decision, not
  this task.
