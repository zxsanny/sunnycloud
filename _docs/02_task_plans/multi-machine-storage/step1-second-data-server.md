# Step 1: zxstation as a second data server (draft, not yet decomposed)

2026-12-03. Parent: `requirements.md` (P1, P3, P4e, E1-E3, T4), `decisions.md` D1 (option A's mechanism), D3 (machines
dial out to the main server, no BitTorrent).

## Outcome

zxstation holds a verified copy of every stored file and an automatic copy of the database. The owner can see how far
behind it is, and a restore of the whole site from zxstation has been tried once.

## What it does

- zxstation connects to rig (rig cannot reach its local network) over HTTPS with its own machine credential, enrolled by
  the admin; never a user's sign-in.
- It copies files exactly as rig stores them (already encrypted), verifies each, and counts it only after that.
- A file rig loses or finds damaged is fetched back from zxstation and verified before use.
- Deletions reach zxstation only after the trash time has passed; a sudden mass deletion stops it and raises an alarm.
- The database is copied automatically and often, and kept readable on zxstation.
- zxstation holds the master key and everything needed to serve the site. Taking over is a switch the admin makes; it
  never takes over by itself. After it, rig must not accept changes until it is brought up to date from zxstation.
- The space it may use is set at install time (R3); when full it stops and says so, and drops no required copy.

## Decision: zxstation can take over

Asked 2026-12-03 (sealed copies only, recommended / able to take over), answer: "Able to take over".

Accepted risk, tagged `revisit-security`: whoever controls zxstation (its administrator, or any program running with
access to the data server's files) can read every file and account. zxstation is also a development machine.

Proposed safeguards: the data server runs under its own system account; the key and database are readable only by it;
the key is not kept on the disk that holds the files; development tools and agents run without access to either.

## Draft acceptance checks

Added by "only seconds": S1-9, with both machines up and linked, the database on zxstation is at most 5 seconds behind (p95),
and an alarm fires when it is more than a minute behind.

| id | check |
|----|-------|
| S1-1 | A new file on rig appears on zxstation, verified, within 15 minutes while both are up and the link is idle |
| S1-2 | With zxstation off for a day, rig works as before; afterwards zxstation catches up without re-copying files it has |
| S1-3 | A file damaged on rig is served correctly after being restored from zxstation; a file damaged on zxstation is detected and re-copied |
| S1-4 | Status shows, for the whole site, files and bytes still missing on zxstation and how far the database copy is behind |
| S1-5 | After the admin's switch, zxstation serves the site under the same address with every file's hash equal to rig's, up to the last replicated database change |
| S1-6 | The master key and the database on zxstation are not readable by any account other than the data server's and the administrator |
| S1-7 | An installation with no second data server behaves and installs as today (AC-22) |
| S1-8 | A returned rig refuses changes until it has been brought up to date |

## Loss window

Asked 2026-12-03 (up to 15 minutes, recommended / only seconds), answer: "Only seconds". The database is replicated
continuously from rig to zxstation; zxstation opens the connection. How that link is carried and authenticated is a design
decision of its own (first task).

Originals on phones leave only once an off-rig database copy lists them (P4c).

Not verified: that the site's public name can be pointed at zxstation (it ran there before 2026-12-02), and throughput
beyond the 100 MB test. The live database was about 10 MB on 2026-12-03.

## Not decided here

Disk on zxstation (need N7). Taking over by itself when rig dies (out: manual). Trash itself is step 2.

## Epic (to be filed)

**Epic id**: E-33 (next free in `_docs/02_document/epics.md`); tracker key: pending

**epic_type**: feature

**Name**: Second data server that can take over

**Goal**: Losing the main server no longer loses the site: zxstation holds a verified copy of every stored file and a
database copy seconds behind, shows how far behind it is, and can serve the site after the admin switches it on, with a
restore from it tried once.

**Scope**: component 21 data_server (proposed, ADR-019), stored-file operations in 04, data server routes in 11, wiring and
commands in 12, replication and installation under `deploy/`, runbooks. An installation without a data server is unchanged.

**Not in this epic**: the 30-day trash (step 2), the gallery, Mac, iPhone and Windows apps and installers, choosing folders
per machine, a pool that adds space, takeover without the admin.

**Tasks** (temporary prefixes, 17 tasks, 66 points)

| Slice | Tasks | Points |
|-------|-------|--------|
| Decisions | 01 | 5 |
| Copy, delay, repair | 02 to 08 | 25 |
| zxstation, database, status, wiring | 09 to 13 | 20 |
| Takeover, fence, return, drill | 14 to 17 | 16 |

**Dependencies**: ADR-019 accepted (task 01); need N7 (disk on zxstation).

## Tasks (drafts, not yet ticketed)

17 specs, 66 points, in `tasks/` (temporary numbers). Size check: above the roughly 26 points last shown for a second
copy and above 20, so nothing is ticketed or implemented before the owner's word. Causes: takeover and return (D6),
continuous replication (D7), a new component and its isolation. Proposed cut: copy first (01-13, 50 points), takeover
later (14-17, 16 points). When approved: tickets, move to `_docs/02_tasks/todo/`, dependency table, and the updates of
`interaction-risks.md`, `system-flows.md` and `architecture.md`.

