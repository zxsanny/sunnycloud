# Design decisions: multi-machine-storage

Came from chat, 2026-12-03 (operator): "the system should allow to store on multiple machines and retrieve from the
multiple machines. Is it implemented? I have rig and zxstation. Use them as multi-machines setup". Not implemented.

## Asked

### D1: what multiple machines must give

**Needs attention because**: it supersedes or amends an accepted architecture decision, decides what survives the loss of
a machine, puts live data on a second host, and changes how stored files are deleted and repaired.
**Came up in**: chat; the missing off-rig backup (need N6, `_docs/OPERATOR_TODO.md`).
**Decision**: one installation is one API process, one PostgreSQL and one local blob volume. The owner wants storage and
retrieval across machines; the words do not say what must happen when a machine is lost, or whether space should grow.

**Evidence**: `_docs/02_document/adr/002_single-host-compose-with-one-api-process.md` (Decision: one Compose project, one
API process, one blob volume); `adr/003_postgresql-metadata-with-plain-file-content.md:57` (the `BlobWriter` /
`BlobReader` traits are the seam; no other backend planned in v1.0); `architecture.md:137` (remote workers out of v1.0);
`src/server/src/root/storage.rs:102` (one `FileBlobReader`); `src/components/04_blobstore/src/reader/finding.rs:25`
(`Corrupt` / `BlobMissing` findings, the place a repair starts); `src/migrations/20261106120000_create_blob_tables.up.sql`
(no digest of the stored bytes); `deployment/deployment_procedures.md:65-99` (manual backup and restore; dump first,
then blobs); `00_problem/acceptance_criteria.md:89` (AC-27: account deletion within 15 min);
`04_deploy/rig_runbook.md:5` (rig is shared; what may be written there).
Network, measured 2026-12-03 from zxstation: ssh to rig on its public address, round trip 18.6 ms; rig to zxstation's
LAN address, port 22: closed. rig `/azaion-media` 1.4 TB free; zxstation `/develop` 290 GB free (84 % used).
**Not verified**: throughput between the machines; the contents of zxstation's unmounted 1.8 TB disk; whether zxstation
is always on; any public reachability of zxstation; sizes of B and C.

| | A: verified second copy with repair | B: the site survives a lost machine | C: pool that adds space |
|---|---|---|---|
| Reversible | yes: additive; the copy can be dropped and rebuilt | costly: database replication, second API, supersedes ADR-002 | costly: where each stored file lives becomes data |
| If it is wrong | leak: zxstation holds encrypted blobs, and names, emails and wrapped keys in database snapshots | data loss or wrong data: two servers accepting writes apart | data loss: with one copy, a lost machine loses its files |
| Standard | pull replication, delayed delete, read repair (common); the small protocol between the two is our own | PostgreSQL streaming replication; the failover rule is our own | own invention (a ready object store would be a new technology, against ADR-003) |
| Critical resource | none named | none named | none named |
| Automation | by itself; manual: prepare a zxstation disk (root), allow one forwarding-only ssh key on rig, read alerts, switch over by hand if rig is lost | manual: a third machine as tie-breaker; the rest not verified | not verified |

**Simplest alternative**: a timer on zxstation that dumps the database and copies the blobs, in the documented order. It
protects the data but the running system never reads from the second machine and does not know whether a copy exists.

**What goes wrong → what happens (option A)**

| who or what is wrong, and in which direction | outcome |
|-----------------------------------------------|---------|
| the copy is behind (link down, zxstation off, disk full) | rig carries on; the newest files exist once; a check must alarm on lag |
| rig deletes too early (clock ahead, a bug) | the copy delays deletion by its own clock and stops on a mass delete; this delay must be squared with AC-27 |
| a file on rig is damaged | it is fetched back and verified before it replaces the damaged one |
| an attacker on zxstation | reads database snapshots unless they are encrypted; blobs stay encrypted (no master key there) |
| an attacker on rig | already holds the live key; verified copies must never be overwritten |
| rig is promoted away while still running | two histories; stop or isolate rig first |

**Recommendation**: A, decided by the only option sized that neither loses data nor needs a new moving part to stay safe.
**Second opinion**: a verified full copy on zxstation, pulled over ssh, used to repair rig's missing or damaged files,
with manual switch-over (about 26 story points): agrees. The session's first draft also served normal reads from the
second machine; with this network that adds a slow path, so A reads from rig and uses the copy only to repair.
**Outcome**: asked 2026-12-03, answer: "Pool that adds space" (option C, not the recommended A). The option's text said:
files spread across machines so their disks add up; with two machines extra space means one copy per file, so losing a
machine loses files; with two copies no space is gained.
**Flagged**: `revisit-security`: database snapshots and encrypted blobs on a second host; deletion delay against AC-27.

### D2: which files survive a lost machine

Asked 2026-12-03 as a requirement (folders you mark / none, only space), answer: "yes, folders you mark. So it would add
redundancy". Marked folders keep two copies; the rest keep one.

### D3: what runs on each machine, and how they synchronise

**Needs attention because**: it supersedes part of ADR-002, adds a storage protocol and a role for other machines, puts
data on them, and decides whether sync depends on one server.
**Came up in**: chat, requirement R2 (daemon on Linux, Windows and macOS; "alternative to resilio sync"; "could use
bittorrent protocol as well").
**Decision**: today one Linux server holds everything and clients sync with it. R2 asks for a daemon on three systems
with syncing; the words allow a server that others join, a server installable anywhere, or devices syncing directly.

**Evidence**: `00_problem/restrictions.md:5` (macOS desktop is v1.1), `:12` (native Rust daemon, Slint settings), `:18`
(2 MiB blocks, BLAKE3, server commit order), `:23` (Docker Compose is the install), `:41` (daemons run at login; a Windows
logon task runs only for a logged-in user, so lending disk space needs its own boot service);
`02_document/adr/002`, `004`, `005:22` (server order resolves conflicts), `012:20`;
`02_document/components/14_desktop_daemon/description.md:125`; `src/desktop/daemon/src/main.rs:1` (`fn main() {}`: the
daemon does not run yet; 19 daemon and 13 settings tasks are in `todo/`); `00_problem/acceptance_criteria.md:56` (AC-26);
`00_research/raw/sync_protocol.md:70` (Syncthing picks conflict losers by file time, unlike AC-8). BitTorrent: BEP 3
(hashed pieces, no peer authentication), BEP 46 mutable torrents (draft; no deletes, conflicts or permissions), BEP 52.
**Not verified**: story points (a rough figure from the independent check); size of B and C; code signing for Windows and
macOS installers; the updater (AC-49) for a storage service.

| | A: one Linux server, all machines join it | B: A, plus the whole server on Windows and macOS | C: devices sync with each other without a server |
|---|---|---|---|
| Reversible | yes: location tables are additive, sync clients unchanged | costly: three server platforms to keep | no: replaces the sync model on deployed clients |
| If it is wrong | data loss if rig drops its copy before the other is proven; a storage machine leaks only encrypted bytes and sizes | as A, plus media files from strangers decoded without today's Linux sandbox (AC-25) | wrong data or data loss: concurrent edits without one order |
| Standard | coordinator with storage nodes (common); our existing block protocol; our own placement | as A; porting is our own work | BitTorrent moves content only; merge and delete rules would be our own |
| Critical resource | none named | none named | none named |
| Automation | by itself; manual: enrol each machine, prepare a disk, code signing, switch over if rig dies | as A, plus per-system server upkeep | not verified |

Protocol under A: the project's own (verified, resumable 2 MiB blocks, BLAKE3); machines dial out to rig. BitTorrent is
not used: with two machines there is no swarm, and it carries no order, deletes or permissions.
Size of A (rough): about 63 points, about 47 with a Linux storage machine first, not counting the unfinished daemon.
Windows and macOS parts need a Windows machine (need N5) and the owner's Mac.

**Simplest alternative**: run Syncthing or Resilio beside sunnycloud. Rejected: a second sync engine and source of truth,
no pooled space, bypasses the mass-delete guard, different conflict rule.

**What goes wrong → what happens (A)**

| who or what is wrong | outcome |
|----------------------|---------|
| a storage machine is off | its single-copy files are unavailable with a clear error; marked files are read from the other copy |
| its disk dies | single-copy files are lost; marked files are copied again |
| copying lags | new marked files exist once for a while; shown and alerted |
| rig dies | no sync at all; recovery needs an automatic database copy on another machine, the master key and the blobs |
| an account is deleted while a machine is off | keys destroyed at once, bytes removed on reconnect; differs from AC-27 (15 min): ask |
| the space cap is lowered below usage | stop placing, move away, never delete an only copy |

**Recommendation**: A, decided by no data-loss risk beyond today's and the simplest design.
**Second opinion**: one coordinator on rig, one installer per system with the roles "sync folders" and "lend disk space",
our own protocol, no BitTorrent: agrees.
**Outcome**: asked 2026-12-03, not decided: the owner is unsure ("probably join one server would fit") and asked for research
into other solutions and what is best for most people (`problem.md` in this folder).
**Flagged**: `revisit-security`: storage machine enrolment and credentials; erase timing against AC-27.

D3 research (2026-12-03): `01_solution/solution_draft01.md`. Two independent research passes that saw neither the
session's preference chose "one server that everyone joins" for most people: agrees. New against D3: a hosted
coordination service is easier for people who run nothing, and a "keeper" copy on zxstation is the smallest first step.
Waiting for the owner.

D3 answer (2026-12-03): "The Main server could be 1, on rig, f.e. Is One server scenario covers these needs?" It does
(`requirements.md`): option A, one main server on rig, is taken; zxstation is a second data server that keeps
everything.

### D4: viewing on computers

Asked 2026-12-03 as a requirement, answer: "Gallery in sunnycloud" (not files in Finder or Explorer that download when
opened).

### D5: iCloud and trash

Asked 2026-12-03: iCloud answer "Replace once proven"; trash answer "Yes, 30-day trash". The trash reverses the recorded
"users get no trash". Version history was not asked for.

### D6: what zxstation can read

**Needs attention because**: keys. | A: sealed copies only (encrypted files, database copies sealed to the owner's age
key; a break-in yields encrypted data) | B: able to take over (master key and readable database; a break-in yields
everything) |. Recommendation: A. Second opinion (the D1 check): no master key on the copy: agrees with A.
**Outcome**: asked 2026-12-03, answer: "Able to take over" (B).
**Flagged**: `revisit-security`: master key and readable database on a development machine
(`step1-second-data-server.md`, safeguards).

### D7: loss window if rig dies

Asked 2026-12-03 as a requirement (up to 15 minutes, recommended / only seconds), answer: "Only seconds".
