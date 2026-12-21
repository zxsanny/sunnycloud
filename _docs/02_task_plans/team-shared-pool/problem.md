---
loop: 13
branch: dev
source: queue_item.md (team-pool/design.md section 4, step 1)
---
# Problem: a typed limit refuses files the disk has room for

Every person has a typed limit (100 GiB by default) that has nothing to do with the disk: 1.4 TB is free while an import of
0.4 TB is refused. Who: the owner and the family on the server. When: every large upload or import, and every look at the
storage meter. Not solving it: the owner raises a number by hand per person and guesses what the disk can hold.

Wanted: people without an own limit share the real free space of the server; the web app says what a person uses and what
is left for everyone.

## Code sections / UI locations for this loop
See `queue_item.md` §Code sections.

## Flagged concerns
| concern | policy / owner | status | severity |
|---|---|---|---|
| One person can fill the disk for everybody | owner 2026-12-21: "quota should be team shared"; an own limit stays available | accepted-risk | medium |
| With `blob_preallocate = false` a running upload does not hold its space, so two uploads may pass the check together | D3 | accepted-risk | low |

## Out of scope
Team folders, storage of members' machines, a pool over more than one disk.
