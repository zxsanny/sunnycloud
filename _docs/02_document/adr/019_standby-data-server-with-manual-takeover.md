# ADR-019: Optional data servers that keep everything and can take over by hand

- **Status**: Accepted (2026-12-05, the owner: "Accept")
- **Date**: 2026-12-03, open points settled or deferred 2026-12-05 (task AZ-4509)
- **Deciders**: the project owner
- **Supersedes**: — (amends ADR-002, ADR-006 and ADR-014 as listed below)
- **Superseded by**: —
- **Amended**: 2026-12-22 (D72, ADR-023): with lent computers the shared space can be larger than a data server's disk, so "keeps everything" means everything that fits. Files leave the main disk also while a data server is connected.
- **Amended**: 2026-12-26: the takeover is dropped (owner: "there will be NO zxstation takeover, remove that"). A data server keeps copies only and never serves the site; OP-7 to OP-10 and AZ-4522 to AZ-4525 are void. Everything below about switching the site over is history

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
| D8 (2026-12-04, 05) | Any number of servers: "Servers could be more, or could be only 1". One server accepts changes, zero or more data servers keep copies. The link is **built in**: each data server dials the main server's own web address; files by HTTPS byte ranges, database replication inside one authenticated WebSocket to the API, which forwards only to its own database. An address setting may point it at a private path. BitTorrent: not now (`01_solution/solution_draft02.md`) |
| D9 (2026-12-05) | Enrolment is **automatic**: "no manual script running for the end users". The admin adds a data server on the admin page, which shows a one-time join code; the new server's setup exchanges it over the link for its own token (hash stored); list, rotate and revoke on the admin page; revoking also cuts replication |
| D10 (2026-12-04) | zxstation **closes the gap** of S1-6: a separate administrator account; working accounts leave the shared Docker engine and lxd; the working account loses sudo; development moves to per-user Docker; rig deploys move to the administrator |
| D11 (2026-12-05) | Keys and secrets are **sealed to the data server**: it makes its own key pair at enrolment; the main server sends the key ring, the key check file and the takeover secrets sealed to it, versioned, on every connect; a new master key becomes current only after every enrolled data server confirms it (admin override with a warning) |
| D12 (2026-12-04) | Removals reach a data server after **30 days** on its own clock; they freeze when 200 or more user files vanish within 24 hours; a daily database copy is kept 37 days; all settings |
| D13 (2026-12-05) | Deleting an account **erases it on every data server within 15 minutes** (AC-27), acting only on an explicit account-deleted mark, also during a freeze |
| D14 (2026-12-05) | Alarms go out by an **outside check-in**: an optional address per machine, called every minute with "all well" or alarm codes and counts; the outside service alerts on an alarm or on silence |

The behaviour of the step (admin-only switch, rig refusing changes afterwards, delayed deletions, mass-delete stop, space limit behaviour, checks S1-1 to S1-9) is the draft text of the step document, not separately asked; accepting this ADR confirms it. Automatic takeover is recorded there as out.

## Decision

We will let an installation optionally add zero or more data servers. Each pulls a verified copy of every stored file over connections it opens itself to the main server's web address, receives the database by continuous replication over the same address, holds the master key delivered sealed to it, and serves the site only after the admin switches it on by hand. Step 1 is built and tried with one data server (zxstation).

### From the owner's decisions and the step's draft behaviour

- Exactly one site accepts changes at any moment. The second machine never takes over by itself.
- Files are copied as the main server stores them (already encrypted) and count only after they are verified.
- The data server opens every connection. It signs in with its own machine credential enrolled by the admin (automatically, D9), never a user's sign-in.
- A file the main server loses or finds damaged is fetched back from the data server and verified before use.
- Deletions reach the data server only after a delay; a sudden mass deletion stops removals and raises an alarm.
- The space the data server may use is set at install time; when full it stops copying, says so and drops no required copy.
- An installation without a data server installs and behaves as today (AC-22).

### Proposed here, accepted together with this ADR

- **A new server component, 21 data_server**, owns the rules that exist only with a second machine: enrolment and authentication of data servers, what has to be copied, the delete delay and mass-delete stop, the space limit, repair exchange, copy status and alarms, and the takeover state (which site may accept changes). It follows ADR-015 (ports in `contracts`, wired by 12). Component 04 gains only operations on one stored file (hand out the stored bytes, check a candidate, install it) and the transfer of its key ring sealed to a data server's public key (`KeyringTransfer`; added by the cumulative review of batches 158-160, 2026-12-05), so key bytes never leave 04 unsealed and 21 never sees them. The sealing is HPKE (RFC 9180) with the X-Wing hybrid post-quantum key exchange (D17, owner 2026-12-06), because sealed bundles cross a proxy that ends TLS and a recording must not open later. Why not extend an existing component: 04's single job is "given one blob id, store or return it" and it knows nothing about accounts, machines or HTTP; the new rules need their own table, run in two roles and are consumed by 11 and 12, and 04 is already the largest component. 12 and 11 hold no business rules. 01 owns user identity; the machine credential follows the precedent of the worker credential, which lives with the component that serves it (08). 08 is media only.
- **One binary, two roles.** The data server runs the same `sunnycloud` release as the main server, in a data-server role, because to take over it needs that whole release anyway.
- **One verification path.** Copies are checked with 04's existing chunk authentication against the file's record; zxstation can do this because it holds the key and the replicated records (D6). No second decrypt path and no second digest.
- **Database replication is PostgreSQL's own**, asynchronous, one slot and one replication login per data server, with `max_slot_wal_keep_size` set before the first slot; only the carrying of its connection is our own code (D8).
- **Replication runs PostgreSQL's own TLS inside the tunnel.** Trial T4 found a CDN proxy that ends HTTPS in front of the public name, so the stream would otherwise be readable to it. The database certificate's fingerprint and each data server's replication password travel in the sealed bundle (D11). The password is made fresh each time the bundle is sealed again and is never stored on the main server; only its SCRAM verifier waits there, and it becomes the login's password when the data server confirms that bundle, so a refused bundle or a lost reply never cuts replication (D21, 2026-12-06). Tokens and file lists still cross that proxy, as user sessions and decrypted user files do today.
- **The data server's own bookkeeping (what it holds, what waits for removal, since when) is kept on the data server**, timed by its own clock, never only in the replicated database.

## Accepted security risk (D6), tag `revisit-security`

Whoever controls zxstation (its administrator, or any program running with access to the data server's files) can read every file and every account. zxstation is also a development machine.

Safeguards: the data server runs under its own system account; the key and database are readable only by it (and the administrator); the key is not kept on the disk that holds the files; development tools and agents run without access to either. Trial T1 showed a plain read refused but a read through the shared container engine allowed; D10 closes that path by taking the working accounts out of that engine (not yet done, owner and root work).

## Open points (settled by task AZ-4509, 2026-12-05)

| id | question | outcome |
|----|----------|---------|
| OP-1 | How is the link carried and authenticated? | D8: built in, over the main server's web address. Trial T3 (one host): replication inside a WebSocket, 5 to 15 ms idle, at most 61 ms under a burst, resumes by itself after a database or API restart. The path between the two hosts through the public proxy is tried in AZ-4518 |
| OP-2 | Enrolment and credential | D9: automatic, join code from the admin page exchanged for a token |
| OP-3 | Who on zxstation can read the key and database | D10: close the gap (trial T1) |
| OP-4 | How keys and secrets reach a data server and follow rotations | D11: sealed to the data server's own key pair, over the link |
| OP-5 | Delete delay, mass-delete stop, account deletion, dated copies | D12: 30 days, 200 files in 24 h, copies kept 37 days; D13: account deletion erases within 15 minutes |
| OP-6 | How an alarm reaches the owner | D14: outside check-in |
| OP-7 | Fencing a returned main server | **void** (takeover dropped 2026-12-26), was deferred: blocks AZ-4523, AZ-4522 |
| OP-8 | Pointing the public name at the promoted server | **void** (takeover dropped 2026-12-26), was deferred: trial T4 shows a CDN proxy in front of the public name, so the candidate is a record change there; blocks AZ-4522, AZ-4525 |
| OP-9 | Switching back, and changes that never reached the copy | **void** (takeover dropped 2026-12-26), was deferred: blocks AZ-4524 |
| OP-10 | Files listed but not yet copied when the main server is lost | **void** (takeover dropped 2026-12-26), was deferred: blocks AZ-4522 |

The copy slice (AZ-4510 to AZ-4521) needs none of the deferred points. They will not be asked: the takeover is dropped.

## Contradictions and tensions found while decomposing

- **C1** S1-2 (zxstation off for a day: rig works as before) and S1-8 (a returned rig refuses changes). A rig that restarts and hears nothing from zxstation cannot tell "zxstation is off" from "zxstation took over" without something outside the two (OP-7).
- **C2** S1-5 asks for every file's hash equal "up to the last replicated database change", but S1-1 lets a file arrive 15 minutes after the change that lists it (S1-9: 5 seconds). The newest files can be listed and missing (OP-10).
- **C3** Continuous replication repeats a wrong deletion within seconds, including the wrapped keys of the deleted files. Delayed file deletion alone then keeps bytes nobody can decrypt. Resolved by D12: daily database copies kept 37 days (task AZ-4519).
- **C4** E1 (everything stored on a data server is encrypted) and E2 (a readable database on zxstation): sunnycloud does not encrypt the database. E1 holds for files only unless the disk under the database is encrypted, which is not verified.
- **C5** The restriction "Docker Compose is the install" and S1-6: on a host whose container engine is shared with development work, a Compose install cannot meet S1-6. Resolved by D10: the working accounts leave the shared engine.
- **C6** `environment_strategy.md` (master-key backup rule): the key is never kept with the data backups. A site that can take over holds key and data on one machine; D6 accepts this for the data server, which does not replace the offline key copies.

## What this changes in accepted ADRs (on acceptance)

| ADR | today | amended to |
|-----|-------|------------|
| 002 | one installation is one Compose project with one API process and one blob volume; other hosts are out | an installation may optionally add zero or more data servers on other hosts (each with its own blob volume, replica database and master key). Still exactly one API process accepting changes. Remote media workers stay out |
| 006 | the master key is mounted in the API container only | the key also lies on each data server, readable by its account only, where it verifies copies and serves after a takeover; it reaches the data server sealed to that server's own key pair (D11), and a new key becomes current only after every data server holds it |
| 014 | exactly two application roles | one replication login per enrolled data server; it is not an application role and reaches the database only through the API's tunnel (D8). A third role, `sunnycloud_replication_admin` (NOLOGIN, only `CREATEROLE REPLICATION`), owns the SECURITY DEFINER functions that create, re-password and drop those logins and slots; the API role may only execute them and stays DML only (D16, 2026-12-05). The role is set up by an automatic step at deploy that uses the database superuser password, before `migrate` |

ADR-003 (database as source of truth, ID-named encrypted files), ADR-004 (epoch and resync, used by the switch), ADR-005 (no trash until step 2) and ADR-015 (ports only) are unchanged.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| Sealed copies only: encrypted files and database copies sealed to the owner's key | The recommendation and the second opinion; the owner chose "able to take over" (D6) |
| A timer on zxstation that dumps the database and copies files | D7 asks for a loss of seconds; the running system would also never know whether a copy exists or repair from it |
| Automatic takeover | With two machines and no third to decide, both could accept changes; the owner's step text says the admin switches |
| Pool that spreads files so disks add up (D1) | Two data servers that each keep everything add no space; it applies when a data server keeps a subset or more exist |
| Syncthing or Resilio beside sunnycloud, or BitTorrent for transfer | A second sync engine and source of truth, other conflict rules, no repair or delete order (D3). BitTorrent re-examined for any count (D8): gains nothing below about 5 holders, carries no database, has no peer authentication; files asked for by id from a source list keep it possible later |
| The operator's own network (WireGuard, ssh) for the link | Every added server needs networking work and root; revoking in the product does not close the path (D8) |
| Secrets copied by a script the administrator runs | The owner wants no manual steps (D9); a forgotten copy leaves new files unreadable on the data server |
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
- A second blob volume, a replica database, a replication login and a new public API surface for a machine must be run and secured; one of those routes leads to database replication, so it is our own security-sensitive code (`revisit-security`).
- The product sends machine status to an outside check-in service when the admin sets one up (alarm codes and counts, no file data).
- Takeover and return are manual procedures with human and root steps; a wrong order can lose recent changes.
- Replication adds a load and a disk-growth risk on the shared host when a data server is off, bounded by the slot cap; a data server past it rebuilds from a fresh copy.
- The newest files can be unavailable after a takeover (C2).
- Every release must also be placed on zxstation, or it cannot take over.

### Neutral / Open

- The release that ships this is not fixed (ADR-016 does not list it).
- Not verified: public reachability of zxstation, replication and file speed between the hosts through the public proxy (AZ-4518), the proxy's handling of a long-lived connection and its terms for bulk transfer, free space needed on zxstation beyond today's data, how often zxstation is off, any run with two or more data servers.

## Evidence

- `_docs/02_task_plans/multi-machine-storage/step1-second-data-server.md` (outcome, behaviour, checks S1-1 to S1-9)
- `_docs/02_task_plans/multi-machine-storage/decisions.md` (D1 to D14)
- `_docs/02_task_plans/multi-machine-storage/01_solution/solution_draft02.md` (any count, BitTorrent, link comparison)
- `_docs/03_implementation/spikes/AZ-4509_second_data_server_trials.md` (T1 to T4)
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
