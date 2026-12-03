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
