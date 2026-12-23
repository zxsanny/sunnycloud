---
kind: queue-item
order: 700
source: _docs/02_task_plans/team-pool/design.md section 4, step 1
origin: operator
depends_on: []
status: claimed
loop: 13
branch: dev
blocked_on:
created: 2026-12-21
scanned: 2026-12-21
---
# One shared pool of space for the people of a server

## Problem
Every person has a typed limit (100 GiB by default) that has nothing to do with the disk: 1.4 TB is free while an import of
0.4 TB is refused.

## Outcome
People without an own limit share the real free space of the server. The web app shows what a person uses and what the team has left.

## Code sections
`src/components/07a_quota/src/` (`ledger_repo.rs`, `admin.rs`, `config.rs`), the free space of `04_blobstore` (`health.rs`,
`writer/volume.rs`), `07_admin`, the quota routes of `11_http_api`, the web storage meter and `QuotasTab.svelte`; desktop and
phone apps read the same answer.

## Acceptance checks
- A person without an own limit may store as much as is free on the file disk above the floor, less what running uploads reserved.
- Two people uploading at once never get more than that together (AC-39, AC-74 reworded for the pool).
- An own limit still holds; people who signed themselves up keep theirs.
- When other programs fill the disk, the shown free space falls.

## Needs
none

## Constraints
The free-space floor stays. Nothing is deleted when the pool shrinks.
