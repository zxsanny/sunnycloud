---
loop: 16
branch: dev
---
# A lent computer keeps a reading connection open

**Task**: AZ-4748_reading_connection
**Name**: A lent computer keeps a reading connection open
**Description**: Files move out to lent computers (step 5 of `team-pool/design.md`).
**Complexity**: 5 points
**Dependencies**: AZ-4742, AZ-4743
**Component**: 21 data_server, 11 http_api
**Tracker**: AZ-4748
**Epic**: AZ-4473

## Problem
Lent computers hold second copies only, so they add no space.

## Acceptance Criteria
Scenarios of `_docs/02_task_plans/files-move-to-lent-space/feature-description.md`.

**AC-1**: The program opens one outgoing WebSocket with its own token, answers pings, and opens it again after a cut, waiting longer after each failure up to a minute.
**AC-2**: The server gets exactly the range it asked for, or an error within 10 seconds without progress; a late answer to an abandoned request is dropped.
**AC-3**: A computer answers only for files in its own store, and never more than 4 MiB for one request; the server never has more than 8 requests open to one computer.
**AC-4**: A frame that answers no open request, or is longer than asked, closes the connection.
**AC-5**: A credential that is refused gets the same 403 as everywhere.

Every criterion has a test of our own logic.

## Constraints
- `decisions.md` D1 to D3 of that folder; D66 (two copies of two people), D68. Ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lent computer. Every time that decides something is the main server's.
- Files up to 500 lines.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: a file may exist only on other people's computers | security audit of this loop | open | High |
