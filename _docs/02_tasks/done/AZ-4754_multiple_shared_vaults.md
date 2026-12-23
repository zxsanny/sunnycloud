---
loop: 17
branch: loop/17-multiple-shared-vaults
---
# Several vaults, each shared on its own

**Task**: AZ-4754_multiple_shared_vaults
**Name**: Several vaults, each shared on its own
**Description**: An account has any number of vaults; the web lists them at `/vaults` and opens each at `/vaults/{vault id}`.
**Complexity**: 5 points
**Dependencies**: AZ-4712, AZ-4713
**Component**: 20 vault_service, 11 http_api, 16 web_app
**Tracker**: AZ-4754
**Epic**: AZ-4473

## Problem
`_docs/02_task_plans/multiple-shared-vaults/problem.md`

## Acceptance Criteria
**AC-1**: An account creates a second vault on another folder; the list route has all, oldest first; each has its own header.
**AC-2**: `/vaults` lists the person's vaults and those shared with them; `/vaults/{vault id}` opens one; leaving it locks it. The id of the vault's folder and the old `/vault` still lead somewhere right.
**AC-3**: A vault is shared from the Vaults page. A member of one vault gets nothing of another vault of the owner.
**AC-4**: A new vault keeps what the browser remembers of the others. A swapped or older vault is refused, also under a new server id. The record from before is taken over.
**AC-5**: An answer about one vault that comes after the person went to another changes nothing there.

Every criterion has a test of our own logic.

## Scope
### Excluded
A list of vaults in the phone app (backlog `phone-list-of-vaults.md`); a passphrase per member (ADR-021).

## Constraints
- The vault format, the vault core and the sharing rules do not change (ADR-021, D53).

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: what a browser does with a vault it has not seen (V4) | owner | decided 2026-12-22: it opens without asking | High |
