# Batch Report

**Batch**: 273 (loop 1, `dev`)
**Tasks**: AZ-4712_shared_vault_header_route
**Date**: 2026-12-19
**Tracker**: AZ-4712 → In Testing (after the commit)
**Last cumulative review**: `cumulative_review_batches_268-270_loop1_report.md` (batches 271–273 since)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4712_shared_vault_header_route | Done | 1 contract, 20 service, 11 routes and handlers, 8 test files, 2 generated, 2 contract docs | 2 new vault service, 3 new HTTP; route inventory and security matrices extended; 11 and 20 crates 612/612 | None open |

What changed (ADR-021):
- 20: `get_shared_header(scope)` answers the owner's header, byte for byte with its `ETag`, when the opened share's item is the
  owner's vault root; `report_shared_unlock_failure(scope)` writes one `vault_failure` event on the owner's vault with the
  member as actor. Any other share is `NotFound`.
- 11: `GET /api/v1/received-shares/{share_id}/vault` and `POST /api/v1/received-shares/{share_id}/vault/unlock-failures`
  (session only, v1.2 builds). The share is opened first, so an ended one is 404 before 20 is asked. No member route
  replaces the header.
- OpenAPI document and the web's generated types regenerated.

AC coverage:

| AC | Test |
|----|------|
| 1 member reads byte for byte with the owner's ETag; stranger and ended share 404 | `20 service_shared::a_member_of_the_vault_root_share_reads_the_owners_header_and_another_share_reads_nothing`; `11 vault::shared::a_member_reads_the_owners_header_with_its_etag`, `an_ended_share_is_404_before_the_vault_is_asked_and_no_route_replaces_the_header`; IDOR matrix (`matrices::vault`, six operations) |
| 2 member cannot replace the header | `11 vault::shared::an_ended_share_is_404_..._and_no_route_replaces_the_header` (PUT is 404); registry lists exactly seven vault operations |
| 3 a failed unlock writes one event on the owner's vault | `20 service_shared::a_members_failed_unlock_is_one_event_on_the_owners_vault_with_the_member_as_actor`; `11 vault::shared::a_members_unlock_failure_is_reported_with_the_opened_share` |

## Code Review Verdict: PASS_WITH_WARNINGS

Two nits: the member GET did not document 400 for a bad `share_id` (fixed); a member can add many `vault_failure` rows
to the owner's audit log, as the owner's own route allows (skipped: the write cap bounds the rate, and the owner sees
the member as actor and can end the share).

## Test Suite

CI-parity gate on `dev`: rust-lint, supply-chain and database checks PASS; web typecheck, lint and tests PASS; server feature legs (vault, test-clock) PASS; OpenAPI drift none; workspace nextest 4392/4581 at full parallelism, the 189 failures (too many database connections) PASS when re-run with `-j 2`.

## Discovered during implementation

| Spec ref | What | Proposed handling | Clarity |
|----------|------|-------------------|---------|
| AZ-4712 outcome "unlock failure goes to the owner's vault" | Needed its own member route (`/received-shares/{share_id}/vault/unlock-failures`); the spec named only the GET. | Added with the GET; listed in the vault contract and API surface. | clear |
