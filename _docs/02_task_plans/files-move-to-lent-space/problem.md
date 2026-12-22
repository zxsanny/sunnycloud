---
loop: 16
branch: dev
source: queue_item.md (team-pool/design.md section 3 and section 4, step 5)
---
# Problem: lent disks add no space

Computers of family members keep encrypted second copies since loop 14, but every file still lies on the main server too. The
owner (2026-12-22): "And all disks would be available under the 1 team? implement it".

Wanted: when the main disk runs full, files leave it once two people's computers hold a proven copy; they open as before, only
slower; the shared space grows by what is lent. Not wanted: a file lost because a computer was removed, went off or lied.

## Code sections / UI locations for this loop
`04_blobstore` (reader, scrub, registry, gc, inventory, stored), `21_data_server` (`lent/`, `lender/`, `lending/`, `copy/`), `11_http_api`
(`registry/storage_machine*`), `07a_quota`, `src/server/src/root`, web: Files viewer, Account page, admin Lent computers, Quotas.

## Flagged concerns
| concern | policy / owner | status | severity |
|---|---|---|---|
| A file leaves the main server too early or its last copies are erased | D66, D68; D2 of `decisions.md` | open | high |
| A new long-lived connection from other people's computers | `revisit-security`, D1 | open | medium |
