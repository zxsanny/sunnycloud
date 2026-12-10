# Design decisions: desktop first-sync merge (AZ-3906)

## Settled by existing text

| question | rule | settled by |
|----------|------|------------|
| After a restore of the server's database: a file this computer had synced and the server does not have | It is uploaded, nothing is deleted | AC-41 (`_docs/00_problem/acceptance_criteria.md`), FT-P-13, NFT-RES-07 |

## Open

### D25: files deleted elsewhere while this computer was away for more than 90 days

**Needs attention because**: it decides whether local files are moved to the trash; two documents contradict each other.
**Came up in**: the design of AZ-3905; known since the test specs as gap G-R4 (`tests/spec-gaps.md`)
**Decision**: the server remembers a delete for 90 days. A computer that was off longer compares its whole folder with the server. A file that was synced, is unchanged here and is missing on the server was deleted on another device. FT-P-14 expects it to disappear here too; `system-flows.md` (flow F14, steps 5 and 6) and AZ-3906 AC-4 upload it again.

**Evidence**: the server tells the two cases apart: `below_purge_horizon` (away too long) against `epoch_changed` and `cursor_ahead` (restored), the epoch first (`src/components/05_sync_feed/src/cursor.rs`, `judge_cursor`); the reason reaches the client (`src/sync-core/src/error.rs`, `ResyncRequired`). The applier already turns "in the index, not in a complete listing" into deletes for one folder (`change_applier/place.rs`, `no_longer_listed`).

| | A: the reason decides: away too long → trash, restored → upload | B: always upload, never delete |
|---|---|---|
| Reversible | the rule: yes, client code only. A file: from the trash of that computer | yes |
| If it is wrong | a file is in the trash of one computer; the server's own copy is gone by then | everything deleted during the absence comes back on every device and counts against the quota |
| Standard | yes: OneDrive's change list has the same two answers | simple, as at the first connection |
| Cost | one branch on the reason, the listing started at the pair's root, 2-3 tests, about 10 documents | 4 documents and FT-P-14 change |
| Automation | by itself below 200 files; from 200 on the user is asked (AC-29) | the user deletes the files again by hand |

**What goes wrong → what happens**

| What | A | B |
|------|---|---|
| A pair was paused or had no disk during a restore, and the computer is away for 90 days later | Files that should be uploaded could go to the trash: a restore merge that is still owed has to be kept per pair | does not occur |
| A page of the listing fails | Nothing is deleted | nothing is deleted |
| The server lists too little (a bug) | Up to 199 files go to the trash, more are held | files are uploaded twice |
| The clock of the server is ahead | The files were really deleted; the result is right | recent deletes come back |

**Recommendation**: A, decided by "automation over manual work"; nothing is lost without a trace, because the files go to the trash and 200 or more wait for an answer.
**Second opinion**: an independent agent proposed A without knowing any option; its citations were opened and hold.
**Outcome**: open (operator row D25)
**Flagged**: no
