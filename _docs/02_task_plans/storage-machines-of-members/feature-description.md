# Feature: family members' computers keep encrypted second copies

A computer that stays on joins as a storage machine and keeps encrypted copies of files it cannot read. This loop is step 4 of
`team-pool/design.md`: second copies only, Linux first. No file leaves the main server and the pool does not grow; that is
`_docs/02_tasks/backlog/files-move-to-lent-space.md`. Decisions: `decisions.md` D1 to D4 (owner, 2026-12-22).

## Tasks

Tickets AZ-4739 to AZ-4745 (31 points: rows 5 and 8, and 7 and 9, are one ticket each); AZ-4746 is the shared space over all disks.

| # | task | points | after |
|---|------|--------|-------|
| 1 | Contracts, tables, join code, token, sign-in, revoke; the "may lend" permission | 5 | |
| 2 | Which files a machine gets, the record of each copy handed out, erase orders (account, file after 30 days, revoked machine) and the mass-deletion stop | 5 | 1 |
| 3 | Random questions that prove a copy, paced; space reports | 5 | 2 |
| 4 | Routes of the storage machine and of its owner, OpenAPI | 3 | 1 to 3 |
| 5 | The program on the lending computer: join, copy, answer, erase, check its own disk, keep its limits | 5 | 4 |
| 6 | A damaged file on the main server is repaired from a lent copy | 3 | 4, 5 |
| 7 | Web: "Storage you lend" on the Account page, all machines and the permission for the admin | 3 | 4 |
| 8 | Install package for Linux | 2 | 5 |
| 9 | ADR, AC-27, privacy page and account deletion text | 2 | |
| | **Total** | **33** | |

## Scenarios

| id | scenario | status | behavior |
|----|----------|--------|----------|
| S1 | A member adds the first computer | confirmed | one-time code on the Account page; the computer joins with it and starts to copy |
| S2 | A person who signed up without an invite tries | confirmed | refused until an admin allows it |
| S3 | A member acts on another member's computer | confirmed | 404, nothing changes |
| S4 | The computer is off for a week | confirmed | nothing breaks; later only the missing files are copied |
| S5 | The connection drops in the middle of a file | confirmed | it goes on where it stopped; the file counts only after its proof |
| S6 | The lent disk is full or its limit is lowered | confirmed | copying stops and says so; the free floor of the computer holds |
| S7 | A copy is damaged or missing | confirmed | the question fails, the copy stops counting and is fetched again |
| S8 | A file is damaged on the main server | confirmed | repaired from a proven copy after the main server's own check |
| S9 | An account is deleted while the computer is off | confirmed | gone from the server in 15 minutes; the computer erases at its next contact |
| S10 | 200 files vanish within a day | confirmed | erasing on lent computers stops until the admin decides; deleted accounts are erased anyway |
| S11 | A computer is removed, or its owner's account is disabled or deleted | confirmed | nothing more is handed out within 5 seconds; it is told to erase everything |
| S12 | The main database is restored from an older copy | confirmed | computers join again; nothing is erased because a row is missing |

Not walked: two computers of one member; a rename of a computer; a second main server after a takeover.

## Fit decisions
See `decisions.md`: D1 separate kind, D2 random questions, D3 erase at reconnect, D4 each registered person.
