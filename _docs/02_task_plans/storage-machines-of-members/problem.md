---
loop: 14
branch: dev
source: queue_item.md (team-pool/design.md section 3 and section 4, steps 4 and 5)
---
**Parked 2026-12-22**, no code written. The owner: "wait, family members just see and use my data". Members do not lend storage.
**Taken up again 2026-12-22**, after an example of what it means. The owner: "aha, that's a nice feature. And all disks would be available under the 1 team? implement it". All disks form one team space.

# Problem: family members cannot lend the disk space they have

Only a machine that holds the master key can keep copies of the files (a data server, ADR-019), so only the owner's own
machines qualify, and they add no space. A family member with a computer that is always on cannot help: giving it the data
server role would give it the key to every person's files.

Who: the owner and the family members of one server. When: the main disk fills, or a second copy is wanted and the owner has
no second machine. Not solving it: the pool stays as large as one disk, and every file has one copy until a data server exists.

Wanted: a member's computer that stays on joins as a storage machine, keeps encrypted copies it cannot read, first as second
copies, later as added space in the pool.

## Code sections / UI locations for this loop
See `queue_item.md` §Code sections.

## Flagged concerns
| concern | policy / owner | status | severity |
|---|---|---|---|
| Files of other people lie, encrypted, on a member's computer | owner 2026-12-21: "each team member could add their storage as well"; `revisit-security` | accepted-risk | medium |
| The main server drops its copy too early (step 5) | D66: only after two machines hold a proven copy | open | high |
