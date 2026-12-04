# ADR-019: Optional second data server that keeps everything and can take over by hand

- **Status**: Proposed
- **Date**: 2026-12-03
- **Deciders**: the project owner
- **Supersedes**: — (on acceptance it amends ADR-002, ADR-006 and ADR-014 as listed below; their text is unchanged until then)
- **Superseded by**: —

## Context

One installation is one Compose project with one API process, one PostgreSQL and one local blob volume (ADR-002). Losing the main server's disks loses everything, and no off-site copy is recorded (need N6). The owner wants storage across two machines: the main server `rig` (shared host, public) and `zxstation` (a Linux development machine on another network; it can open connections to rig, rig cannot reach its local network).

Step 1 of the storage plan (`_docs/02_task_plans/multi-machine-storage/step1-second-data-server.md`): zxstation holds a verified copy of every stored file and an automatic copy of the database, the owner sees how far behind it is, can switch the site to it, and has tried a restore from it once.

- Acceptance criteria touched: AC-22 (one-machine install within 30 minutes), AC-21 (revocation within 5 s), AC-27 (account deletion within 15 min), AC-41 (resync after a restore), AC-43 (envelope encryption, master key), AC-73 (listed files whose bytes are missing show as unavailable), AC-80 (no false corruption report)
- Restrictions touched: Docker Compose is the install; operator hardware only; backup and restore documented and tested

## Owner decisions (all asked or given 2026-12-03, `decisions.md`)

| id | decision |
|----|----------|
| D1 | Asked what multiple machines must give: "Pool that adds space" (not the recommended verified second copy). With two data servers that each keep everything the disks do not add up, so the pool is not part of step 1 |
| D2 | Marked folders keep two copies. In step 1 zxstation keeps everything, so every file has two copies |
| D3 | One main server (rig); other machines dial out to it; the project's own protocol, no BitTorrent. zxstation is a second data server |
| D5 | 30-day trash: wanted, but it is step 2 |
| D6 | zxstation is **able to take over**: it holds the master key and a readable database. Chosen against the recommendation (sealed copies only) |
| D7 | Loss window if rig dies: **only seconds**, so the database is replicated continuously |
| R3, R4 | The installer asks which disk or folder to use and how much space; zxstation uses its 1.8 TB disk (erasing it needs the owner's word after its contents are seen, need N7) |
| P1 | The admin marks machines as data servers; each keeps a verified full copy of everything |
| E1 | What sunnycloud stores on a data server is encrypted (true for files today; see contradiction C4) |

The behaviour of the step (admin-only switch, rig refusing changes afterwards, delayed deletions, mass-delete stop, space limit behaviour, checks S1-1 to S1-9) is the draft text of the step document, not separately asked; accepting this ADR confirms it. Automatic takeover is recorded there as out.

## Decision

We will let an installation optionally add one second data server that pulls a verified copy of every stored file over connections it opens itself, receives the database by continuous replication, holds the master key, and serves the site only after the admin switches it on by hand.

### From the owner's decisions and the step's draft behaviour

- Exactly one site accepts changes at any moment. The second machine never takes over by itself.
- Files are copied as the main server stores them (already encrypted) and count only after they are verified.
- The data server opens every connection. It signs in with its own machine credential enrolled by the admin, never a user's sign-in.
- A file the main server loses or finds damaged is fetched back from the data server and verified before use.
- Deletions reach the data server only after a delay; a sudden mass deletion stops removals and raises an alarm.
- The space the data server may use is set at install time; when full it stops copying, says so and drops no required copy.
- An installation without a data server installs and behaves as today (AC-22).

### Proposed here, accepted together with this ADR

- **A new server component, 21 data_server**, owns the rules that exist only with a second machine: enrolment and authentication of data servers, what has to be copied, the delete delay and mass-delete stop, the space limit, repair exchange, copy status and alarms, and the takeover state (which site may accept changes). It follows ADR-015 (ports in `contracts`, wired by 12). Component 04 gains only operations on one stored file (hand out the stored bytes, check a candidate, install it). Why not extend an existing component: 04's single job is "given one blob id, store or return it" and it knows nothing about accounts, machines or HTTP; the new rules need their own table, run in two roles and are consumed by 11 and 12, and 04 is already the largest component. 12 and 11 hold no business rules. 01 owns user identity; the machine credential follows the precedent of the worker credential, which lives with the component that serves it (08). 08 is media only.
- **One binary, two roles.** The data server runs the same `sunnycloud` release as the main server, in a data-server role, because to take over it needs that whole release anyway.
- **One verification path.** Copies are checked with 04's existing chunk authentication against the file's record; zxstation can do this because it holds the key and the replicated records (D6). No second decrypt path and no second digest.
- **Database replication is PostgreSQL's own**, not a home-made copier.
- **The data server's own bookkeeping (what it holds, what waits for removal, since when) is kept on the data server**, timed by its own clock, never only in the replicated database.

## Accepted security risk (D6), tag `revisit-security`

Whoever controls zxstation (its administrator, or any program running with access to the data server's files) can read every file and every account. zxstation is also a development machine.

Proposed safeguards: the data server runs under its own system account; the key and database are readable only by it (and the administrator); the key is not kept on the disk that holds the files; development tools and agents run without access to either. These safeguards are not yet shown to be achievable on this host (open point OP-3).

## Open points (not decided; owned by task `AZ-4509_takeover_design_decisions`)

| id | question | candidates seen so far (none chosen) |
|----|----------|--------------------------------------|
| OP-1 | How is the database replication link (and the file transfer) carried and authenticated? The public name sits behind an HTTP-only proxy service, and rig is shared with no passwordless sudo | a forwarding-only ssh key on rig; a direct TLS port with client certificates (root steps); a private tunnel between the two hosts; a tunnel through HTTPS |
| OP-2 | How is a data server enrolled, and what credential does it hold, rotate and lose on revocation? | a secret file like the worker token; a one-time enrolment token exchanged for a revocable credential stored as a hash |
| OP-3 | How does the data server run on zxstation so that no other account can read the key and database? Access to a shared container engine is equal to administrator access, and on a development machine the working accounts usually use the shared engine | its own rootless container engine; native system services; removing development accounts from the shared engine |
| OP-4 | How do the master key and the other secrets reach zxstation, and how do they stay current after a rotation (AC-43)? | the administrator carries them by hand; an encrypted transfer over the link |
| OP-5 | How long is the delete delay before step 2 brings the 30-day trash; what counts as a sudden mass deletion; does account deletion (AC-27, 15 min) skip the delay; must dated database copies be kept as long as the delay (see C3)? | proposed in tasks AZ-4514 and AZ-4519, all values configurable |
| OP-6 | How does an alarm reach the owner? The product bundles no monitoring or notification channel | status and health only; a scheduled check that mails or notifies |
| OP-7 | How is a returned main server fenced when it cannot reach zxstation's network and zxstation being off must not stop it (see C1)? | the switch requires the admin to confirm rig is stopped or fenced; rig checks who serves the public name before accepting changes; zxstation tells rig on the first contact; a combination |
| OP-8 | How does the switch point the public name at zxstation? Public reachability of zxstation is not verified | a DNS record change at the proxy service; a tunnel to the proxy service; a relay |
| OP-9 | How is rig brought up to date and the site switched back, and what happens to changes rig accepted that never reached zxstation? | proposed in task AZ-4524: keep rig's old data aside and list the differences |
| OP-10 | Files are allowed 15 minutes to arrive but the database only seconds: what does the admin accept for files listed but not yet copied when rig is lost (see C2)? | proposed in task AZ-4522: shown as unavailable and counted before the switch |

## Contradictions and tensions found while decomposing

- **C1** S1-2 (zxstation off for a day: rig works as before) and S1-8 (a returned rig refuses changes). A rig that restarts and hears nothing from zxstation cannot tell "zxstation is off" from "zxstation took over" without something outside the two (OP-7).
- **C2** S1-5 asks for every file's hash equal "up to the last replicated database change", but S1-1 lets a file arrive 15 minutes after the change that lists it (S1-9: 5 seconds). The newest files can be listed and missing (OP-10).
- **C3** Continuous replication repeats a wrong deletion within seconds, including the wrapped keys of the deleted files. Delayed file deletion alone then keeps bytes nobody can decrypt (OP-5; task AZ-4519).
- **C4** E1 (everything stored on a data server is encrypted) and E2 (a readable database on zxstation): sunnycloud does not encrypt the database. E1 holds for files only unless the disk under the database is encrypted, which is not verified.
- **C5** The restriction "Docker Compose is the install" and S1-6: on a host whose container engine is shared with development work, a Compose install cannot meet S1-6 (OP-3).
- **C6** `environment_strategy.md` (master-key backup rule): the key is never kept with the data backups. A site that can take over holds key and data on one machine; D6 accepts this for the data server, which does not replace the offline key copies.

## What this changes in accepted ADRs (on acceptance)

| ADR | today | amended to |
|-----|-------|------------|
| 002 | one installation is one Compose project with one API process and one blob volume; other hosts are out | an installation may optionally add one data server on a second host (second blob volume, replica database, master key). Still exactly one API process accepting changes. Remote media workers stay out |
| 006 | the master key is mounted in the API container only | the key also lies on the data server, readable by its account only, where it verifies copies and serves after a takeover |
| 014 | exactly two application roles | a third database login exists for replication when a data server is enrolled; it is not an application role (exact rights follow OP-1) |

ADR-003 (database as source of truth, ID-named encrypted files), ADR-004 (epoch and resync, used by the switch), ADR-005 (no trash until step 2) and ADR-015 (ports only) are unchanged.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| Sealed copies only: encrypted files and database copies sealed to the owner's key | The recommendation and the second opinion; the owner chose "able to take over" (D6) |
| A timer on zxstation that dumps the database and copies files | D7 asks for a loss of seconds; the running system would also never know whether a copy exists or repair from it |
| Automatic takeover | With two machines and no third to decide, both could accept changes; the owner's step text says the admin switches |
| Pool that spreads files so disks add up (D1) | Two data servers that each keep everything add no space; it applies when a data server keeps a subset or more exist |
| Syncthing or Resilio beside sunnycloud, or BitTorrent for transfer | A second sync engine and source of truth, other conflict rules, no repair or delete order (D3) |
| Put the copy rules into 04 blobstore | Doubles 04's responsibility with accounts-wide policy, machine credentials and two runtime roles |
| Build the data server on the desktop daemon | The daemon does not run yet, and a takeover needs the server release, not a client |

## Consequences

### Positive

- Losing rig's disks no longer loses the files or, beyond seconds, the database.
- A damaged or missing file on rig is repaired by the running system.
- The site can be served from a second place without rebuilding it from backups.
- Single-machine installs are unaffected.

### Negative

- A second machine holds everything needed to read all data (accepted, `revisit-security`).
- A second blob volume, a replica database, a replication login and a new public API surface for a machine must be run and secured.
- Takeover and return are manual procedures with human and root steps; a wrong order can lose recent changes.
- Replication adds a load and a disk-growth risk on the shared host when zxstation is off.
- The newest files can be unavailable after a takeover (C2).
- Every release must also be placed on zxstation, or it cannot take over.

### Neutral / Open

- The release that ships this is not fixed (ADR-016 does not list it).
- Not verified: public reachability of zxstation, throughput over the public path, free space needed on zxstation beyond today's data, how often zxstation is off.

## Evidence

- `_docs/02_task_plans/multi-machine-storage/step1-second-data-server.md` (outcome, behaviour, checks S1-1 to S1-9)
- `_docs/02_task_plans/multi-machine-storage/decisions.md` (D1 to D7)
- `_docs/02_task_plans/multi-machine-storage/requirements.md` § Requirements, § Encryption, § Trash
- `_docs/02_document/adr/002_single-host-compose-with-one-api-process.md` § Decision
- `_docs/02_document/adr/006_application-level-envelope-encryption-of-blobs.md` § Decision (Keys)
- `_docs/02_document/adr/014_two-database-roles-with-row-level-security.md` § Decision
- `_docs/02_document/components/04_blobstore/description.md` § 3, § 4
- `_docs/02_document/components/21_data_server/description.md`
- `_docs/02_document/deployment/environment_strategy.md` § Master-key backup rule
- `_docs/04_deploy/rig_runbook.md` (shared host, root steps belong to the owner)
- `src/server/src/serve/start.rs` (start checks: key, `.epoch` marker), `src/server/src/root/storage.rs` (one blob reader and writer)

## Notes

Accept this ADR only after the open points are answered (task AZ-4509). Re-open D6 if zxstation gains more users or leaves the owner's control. Taking over by itself needs a third machine and its own ADR.
