# Design decisions: files-move-to-lent-space (AZ-4746)

Given by the owner: all disks form one team space ("aha, that's a nice feature. And all disks would be available under the 1 team?
implement it", 2026-12-22); always two copies, on computers of two people (D66); both are asked again before the server drops its
file (D68).

### D1: how a file that lies only on lent computers is opened

**Needs attention because**: a protocol that programs on other people's computers will speak, and it decides whether such a file is
usable at all.
**Decision**: the lent computers only connect out and have no key; home upload is slow (20 Mbit/s: 1 GB in about 7 minutes).

| | A: live relay, piece by piece | B: bring the whole file back first, then open it |
|---|---|---|
| Reversible | yes on the server; the messages are versioned, lent computers update their program | yes |
| If it is wrong | outage of one file; every 64 KiB chunk is authenticated (`04_blobstore/src/reader/file.rs`) | the same |
| Standard | a connection kept open by the computer (`21/src/tunnel_client.rs` does it for data servers) | the repair of AZ-4744 |
| Critical resource | none named; every view costs the holder's upload | none named; needs free room exactly when the disk is full |
| Automation | by itself | by itself |

**Seen by a person**: A: photos and documents open after about a second or two, a video starts and can be skipped through. B: a big
video opens only after minutes.
**Second opinion** (independent agent, Opus, 2026-12-22): A, without a cache on the server's disk at first; previews never leave the
server; the error code stays `content_unavailable`, because deployed desktop programs stop on a code they do not know.
**A second check, asked about D2, preferred B** (the file then stays 30 days): simpler, but about 27 minutes for 4 GB at 20 Mbit/s.
**Recommendation**: A, decided by a usable result; B stays possible as an addition for files opened often.
**Outcome**: asked 2026-12-22 (D71), answer: "Play it straight away" (A)
**Found by the check, to build in**: a removed computer is told to erase everything at once
(`contracts/21_data_server/storage_machines.md:29`); that order must wait until the file is safe elsewhere. "Held elsewhere" is an explicit
mark in the database, never concluded from a missing file. Restore from the trash (`04_blobstore/src/registry/mod.rs:119`), the scrub,
the copy source of a data server and the hand-out to a new lender all take "not on the main disk" for damage today.
**Flagged**: `revisit-security`

### D2: which files leave, and what is checked

**Mostly settled**: "when the main disk needs room" (`files-move-to-lent-space.md`), both computers asked again before the drop, random
pieces opened with the file's key afterwards (`storage-machines-of-members/decisions.md` D2), two copies of two people (D66).
**Taken from the second opinion** (independent agent, Opus, 2026-12-22), all of it on the side of no lost file:
- Start when less than 15% of the main disk is free, stop at 20%; the largest files older than 30 days first; previews never leave.
- One transaction rechecks both fresh answers, both owners and the last contact, and writes an explicit "moved out" mark; only then is
  the server's file deleted.
- A holder that fails a check, is removed or is silent for 7 days: the file comes back from the other holder at once and gets a new
  second copy. A computer being removed, and an owner's account being deleted, first give their files back ("leaving").
- A moved file is never listed for fetching from the server, and a copy of it is never erased for a lowered limit or a wrong answer
  before another good copy exists (`lent/step_repo.rs:26,124`, `lent/repo.rs`, `lender/pass.rs`).
- Upload admission keeps measuring the real main disk.
**To tell the owner before the first move**: a backup of the server's files no longer holds moved files; if both computers are lost
within the same week, the file is lost.
**Acceptance criteria to reword**: AC-39 and AC-74 (shared space is tied to the main disk), AC-2 and the 5 ms of AC-43 (only for files on
the main disk).
**Flagged**: `revisit-security`

### D3: files that moved out, and the owner's own full-copy server (zxstation)

**Needs attention because**: ADR-019 promises that a data server "keeps a verified full copy of everything"; a pool larger than its disk
ends that. No data server is enrolled today; zxstation is planned (N7, N8).

| | A: nothing leaves while a full-copy server is connected | B: files may leave, and zxstation keeps a copy as long as it has room |
|---|---|---|
| Reversible | yes | yes |
| If it is wrong | nothing: the space does not grow while zxstation is connected | data loss only if both lent computers fail and zxstation had no room |
| Standard | keeps ADR-019 as it is | changes the promise of ADR-019 to "everything that fits" |
| Critical resource | none named | none named |
| Automation | by itself | by itself; an alarm when zxstation is full |

**Second opinion** (independent agent, Opus, 2026-12-22): A.
**Recommendation**: B. Decided by what the owner asked for (all disks, one space): with A the space stops growing on the day zxstation
joins. A third copy on the owner's own machine also makes a moved file safer than two lent copies alone.
**Outcome**: asked 2026-12-22 (D72), answer: "Family disks still add space" (B)
**Flagged**: `revisit-security`
