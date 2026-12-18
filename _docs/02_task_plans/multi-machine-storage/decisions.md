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

## Decisions of task AZ-4509 (open points of ADR-019)

Trials and host facts they rest on: `_docs/03_implementation/spikes/AZ-4509_second_data_server_trials.md`.
Paths below are relative to `_docs/` unless they start with `src/`, `deploy/` or `scripts/`.

### D8: the link between rig and zxstation (OP-1)

**Needs attention because**: authentication, a new database login, changes on a shared production host.
**Came up in**: AZ-4509, ADR-019 OP-1; blocks AZ-4516, AZ-4517, AZ-4518.
**Decision**: rig's database is reachable inside its own Compose network only; zxstation must follow it continuously and
copy every stored file over connections it opens itself; the public name carries HTTP only, through a proxy with a 100 MB
body limit; changes on rig that need root are the owner's.

**Evidence**: `deploy/compose.yml:62-65` (backend network), `:163-185` (db service, no published port);
`deploy/rig/compose.rig.yml:101-103` (db override); `deploy/rig/Caddyfile.rig` (Caddy trusts the network gateway for the
client address); `deploy/postgres/initdb.d/10-roles.sh` (roles are created on an empty volume only);
`02_tasks/todo/AZ-4516_data_server_routes.md` (routes on the public name), `AZ-4518_database_replication_and_lag_alarm.md`;
`04_deploy/rig_runbook.md:5` (what may be written on rig); `00_problem/acceptance_criteria.md` AC-22, AC-43, AC-59;
trial T2 (about 32 MB/s over ssh).
**Not verified**: speed over the public name; two ssh streams at once; replication itself (trial after the answer).

| | A: a forward-only account of its own on rig, files and database over ssh | B: a restricted key on the deploy account, files over the public name | C: a private network between the hosts (WireGuard) | D: a published database port with TLS client certificates |
|---|---|---|---|---|
| Reversible | yes: configuration on two hosts, no data or client change | yes | yes | yes |
| If it is wrong | leak: a stolen ssh key reaches a database password prompt and the web server; with the passwords, the database or the encrypted files | leak and more: the account can run containers on rig, so one wrong restriction gives a zxstation key the whole host | leak: a stolen tunnel key reaches whatever the tunnel exposes | leak: the database listens to the whole internet |
| Standard | OpenSSH forwarding, PostgreSQL streaming replication | the same | WireGuard | PostgreSQL TLS client certificates |
| Critical resource | none named | none named | none named | none named |
| Automation | by itself after set-up; manual: root once on rig (account, sshd block), replication role, slot and retention cap once per database volume | by itself; manual: one key line, role, slot, cap | manual: root on both hosts, open a UDP port on rig | manual: certificates and their renewal |

**Simplest alternative**: B (no root on rig). It lost on what a mistake in it costs.
**What goes wrong**: zxstation off: rig keeps change history up to a cap, then drops it and zxstation rebuilds its copy
(today there is no cap, so it is set before the slot exists). A rig deploy restarts the database: replication reconnects.
A wrong deletion on rig replicates within seconds whatever the link (D12). Lag measured from clocks misleads when they
differ: measure from log positions and zxstation's own clock.
**Recommendation**: A, decided by the only option sized that neither exposes the database nor puts a root-equivalent
account behind the key.
**Second opinion**: a forward-only account on rig outside `docker` and `sudo`, two ssh connections (database, files), no
published port: agrees. The ordinary data server routes stay as AZ-4516 drafts them; only the address zxstation calls is
configuration, so another installation may use the public name.
**Outcome**: asked 2026-12-04, not decided. Answer: "2 main servers is just a my setup. Servers could be more, or could
be only 1. Research what's the best way to fulfil any configuration. I can think of bittorrent protocol to sync between
them". Research: `01_solution/solution_draft02.md`. Asked again below.
**Flagged**: `revisit-security`: new way into rig; replication login (reads the whole database).

#### D8, asked again: the link for any number of servers

**Decision**: the product must work with one server, two or many. Whatever the count, one server accepts changes and the
others open every connection to it. Open: whether the product itself carries the database replication over its web
address, or takes addresses of a network the operator builds. BitTorrent carries files only, not the database, and gains
nothing below several holders (research).

| | A: built in, over the main server's web address (an address setting may point it at a private path) | B: the operator's own network; the product takes addresses | C: built in with iroh (direct between machines behind NAT) |
|---|---|---|---|
| Reversible | yes: B stays possible through the address setting | yes | costly: a second identity system on every server |
| If it is wrong | leak: a fault in our tunnel leads a holder of a stolen credential towards replication; the replication password is still needed | outage or leak, as good as each operator's set-up | leak; relays see traffic volume |
| Standard | ranged HTTPS; a WebSocket tunnel of our own around PostgreSQL replication | ssh, WireGuard and the like | a young library |
| Critical resource | none named | none named | none named |
| Automation | by itself: join code, one command | manual per server: keys, accounts, firewall, often root | by itself; relays to choose or run |

**Simplest alternative**: B, no new product code. It leaves every installation to do its own networking.
**What goes wrong**: the proxy cuts the connection: replication reconnects; the main server restarts: the same; a revoked
server: refused and its tunnel closed within 5 s; a main server with no reachable address: A needs the operator's network
too; a proxy's terms or speed: point the address setting at a private path.
**Recommendation**: A, decided by the only option where adding a server needs no networking work. Its price is our own
code on a security-sensitive route, and on the owner's hosts the traffic would use the public proxy unless a private
path is set.
**Second opinion**: the product carries files and replication over the main server's own HTTPS address, with a per-server
token and the replication password, and an optional address override: agrees (the link research). The earlier second
opinion on the two-host question chose a forward-only ssh account: it did not have the any-count requirement.
**Outcome**: asked 2026-12-05, answer: "ok, make it built-in" (option A, the recommendation), after two explanations: how
users could later read from any server (a separate later step; either link allows it), and why BitTorrent does not solve
the link (it needs a path of its own, cannot pass an HTTP-only proxy, carries no database, has no peer authentication).
**Flagged**: `revisit-security`: a route towards database replication on a public address; replication login.

### D9: enrolment and credential of a data server (OP-2)

**Needs attention because**: authentication of a machine that can read every stored file.
**Came up in**: AZ-4509, ADR-019 OP-2; blocks AZ-4510, AZ-4511, AZ-4516.
**Decision**: the product knows user sessions, device tokens and one media-worker secret file. A second machine needs its
own credential that the admin can see, change and take away.

**Evidence**: ADR-019 Decision ("its own machine credential enrolled by the admin");
`src/components/08_media_jobs/src/worker_auth.rs` (digest and constant-time compare); `src/shared/ids_hashing/src/token.rs`
(token kinds); `02_tasks/todo/AZ-4511_data_server_enrolment.md`, `AZ-4516_data_server_routes.md`;
`00_problem/acceptance_criteria.md` AC-21, AC-59; `02_document/deployment/deployment_procedures.md` "Restore procedure".
**Not verified**: the rights the replication cut-off needs.

| | A: the admin enrols on rig's command line; a random token shown once, only its hash stored | B: a secret file on both hosts, like the media worker's | C: a one-time enrolment code that the machine exchanges for its credential |
|---|---|---|---|
| Reversible | yes: another form can be added | yes | yes |
| If it is wrong | leak: a stolen token reads the encrypted files and their list, and can offer false repairs | leak, and revoking means editing files and restarting the site | leak, plus a public route that takes codes without sign-in |
| Standard | hashed bearer token, as invites | the worker secret | enrolment exchange |
| Critical resource | none named | none named | none named |
| Automation | manual: enrol, place the token file; rotate and revoke by command | manual: edit and restart for every change | manual: carry the code; the exchange is automatic |

**Simplest alternative**: B. It cannot list or revoke a machine while the site runs.
**What goes wrong**: a restored older database revives a revoked token (the restore steps get a revoke step); revoking the
token alone leaves the database replication running, so revoking also has to cut the replication login, its slot and the
way in (D8); nothing recalls what the machine already holds.
**Recommendation**: A.
**Second opinion**: command line on the main server only, a random 256-bit token shown once, hash stored, immediate
rotate and revoke checked on every request, revocation cuts replication too: agrees.
**Outcome**: asked 2026-12-05, answer, in place of an option: "that should be done in an automated way, so no manual script
running for the end users". Read as: enrolment without commands or hand-carried token files. The admin adds a data
server on the admin page, which shows a one-time join code (long, random, single use, short expiry); the new server's
setup takes the code and exchanges it over the link (D8) for its own token, stored only as a hash on the main server and
kept by the data server itself. Listing, rotating and revoking are admin page actions; revoking also cuts replication.
This is option C, with the code long enough that guessing it is not a risk, plus the admin page. The same direction applies
to D11: its option A (a script run by the administrator) no longer fits, so D11 is re-examined.
**Flagged**: `revisit-security`.

### D10: who on zxstation can read the master key and the database (OP-3)

**Needs attention because**: keys and every user's data on a development machine.
**Came up in**: AZ-4509, ADR-019 OP-3 and C5, check S1-6; blocks AZ-4517, AZ-4518, AZ-4519.
**Decision**: S1-6 allows only the data server's account and the administrator to read the key and database. On zxstation
every login account is an administrator and uses one shared container engine, which reads any file without a password
(trial T1). The working account, where coding agents run, also holds the login that deploys rig and owns rig's secret
files.

**Evidence**: trial T1; `04_deploy/rig_runbook.md:16`, `:36` (deploys from a zxstation checkout; secret files of the
deploy account); `02_tasks/todo/AZ-4517_data_server_account_and_install.md` (AC-2, Risk 1);
`02_task_plans/multi-machine-storage/step1-second-data-server.md` S1-6; ADR-019 C5, accepted risk D6;
`scripts/dev/docker-host-setup.sh` (development tooling works on the shared engine).
**Not verified**: that the project's test stacks and the other projects run under a per-user rootless engine (not
installed; needs root); an attempt from a separate account without administrator rights.

| | A: close it: working accounts leave the shared engine | B: data server in its own account, accept the gap | C: a separate machine nobody develops on |
|---|---|---|---|
| Reversible | costly: development moves to per-user engines | yes, but anything already read stays read | costly: a machine |
| If it is wrong | leak through a root path left open | leak: any program in a working account reads every file and account | leak only through that machine |
| Standard | administrator-only container engine, rootless engines for development | file ownership; the engine rule is not met | physical separation |
| Critical resource | none named | none named | none named |
| Automation | manual: root work once (an admin account agents never use; group and sudo changes; per-user engines; move other projects' containers; protect the engine's data folders; move rig access to the admin account) | manual: create the account and folders | manual: provide and set up the machine |

**Simplest alternative**: B without even an account of its own (a protected folder). Trial T1 shows the engine reads it.
**What goes wrong**: a leftover group membership or a session started before the change keeps the old rights; an agent's
code that the administrator later builds runs with the key; a stolen machine yields both (the disks are not encrypted by
sunnycloud, ADR-019 C4).
**Recommendation**: A, decided by an option that leaks losing to one that does not. Its cost to the machine is high.
**Second opinion**: administrator-only engine, rootless engines for development, rig access moved to the administrator; if
the owner will not do that, record S1-6 as not met: agrees.
**Outcome**: asked 2026-12-04, answer: "Close it" (option A, the recommendation). The option's text said: a separate
administrator account that agents never use; working accounts leave the shared Docker engine and lxd, the working account
loses sudo; development moves to a per-user Docker; rig deploys move to the administrator; big one-off root work, other
projects' containers must move; not yet tried.
**Flagged**: `revisit-security` (with D6).

### D11: how the master key and secrets reach zxstation and stay current (OP-4)

**Needs attention because**: keys.
**Came up in**: AZ-4509, ADR-019 OP-4; blocks AZ-4517.
**Decision**: rig generates its secrets; zxstation needs the master key ring, the key check file, the database URLs and
password, the share-grant key, the sign-in client secrets and settings. A rotation on rig (AC-43) rewraps file keys, which
replication delivers within seconds.

**Evidence**: `deploy/rig/rig-secrets.sh` (secret names); `src/components/04_blobstore/src/keyring/ring.rs` (the highest
key id wraps new files unless `master_key_current` says otherwise); `keyring/mod.rs` (`init_key_check` writes an audit row
first, so it cannot run against a read-only copy; without the key check file a volume with rows refuses to load);
`deploy/compose.yml` and `deploy/rig/compose.rig.yml` declare no second key file; `02_document/components/21_data_server/description.md`
§7 (no key travels through the data server routes); `02_document/deployment/environment_strategy.md` master-key rule.

| | A: the administrator runs one script that copies them from rig over their own login | B: the data server fetches the key over its link | C: encrypted copies in this public repository |
|---|---|---|---|
| Reversible | yes: files only | yes | no: public ciphertext stays public |
| If it is wrong | outage: a stale key means newer files cannot be opened there | leak: one stolen machine credential yields the key and the files | leak, if the opening key is ever lost to someone |
| Standard | secret provisioning over ssh, a script of our own | own protocol for a key | SOPS + age, as the MVP uses (D15) |
| Critical resource | none named | none named | none named |
| Automation | manual: run at install and at each rotation or secret change; by itself: zxstation alarms when the database names a key it lacks | by itself | manual: encrypt and commit at each change |

**Simplest alternative**: copying by hand, no script. Hand copies drift silently and there are several files.
**What goes wrong**: a rotation done in the wrong order leaves rows zxstation cannot open: the runbook order is add the new
key on rig without using it, copy, switch, copy again, rewrap. An interrupted copy keeps the old set. A copy never
removes an older key, which dated database copies still need.
**Recommendation**: A, decided by the only option that neither sends the key over the data server's link nor publishes it.
**Second opinion**: a script the administrator runs over their own login to rig, proven before it replaces the old set,
with an alarm for an unknown key id: agrees.
**Outcome**: not asked. Superseded by the owner's direction on D9 (2026-12-05): no manual script for operators.

#### D11, asked again: keys and secrets delivered by the product

**Decision**: with enrolment automatic (D9), the keys must reach a data server, and follow rotations, without any copy by
hand. The data server already has an authenticated link (D8).

**Evidence** (beyond the first card): `keyring/mod.rs:186-192` (`create_key_check` refuses when files exist, so a new data
server cannot make its own key check file), `mod.rs:198-233` (`update_key_check` adds new ids only when a known key
verifies: the data server's own check file can anchor what it receives), `keyring/secret.rs` (`MasterSecret` not `Clone`),
`src/server/src/key_commands.rs` (rotation: add, set current, restart, rewrap); `src/Cargo.lock` holds no X25519 or age
crate; `21_data_server/description.md:55` and `deployment/environment_strategy.md:90` say no key leaves the API container,
and change with this decision.
**Not verified**: whether a service in front of the main server's address decrypts TLS; whether the data server can restart
itself under the isolation chosen in D10.

| | A: a sealed bundle over the link: at enrolment the data server makes its own key pair; the main server seals the key ring, the key check file and the takeover secrets to it; versioned, fetched on every connect | B: the same bundle over the link, protected only by HTTPS and the machine token | C: the administrator's script of the first card |
|---|---|---|---|
| Reversible | yes | yes | yes |
| If it is wrong | leak only with the data server's private key, which never leaves it; a stolen token alone yields encrypted files only | leak: whoever holds the token, and any service that decrypts the HTTPS, gets the master key | outage: a forgotten copy leaves newer files unreadable there |
| Standard | public-key sealing (X25519, e.g. the age format); one new crate | bearer token over HTTPS | secret copy over ssh |
| Critical resource | none named | none named | none named |
| Automation | by itself: delivery and rotation; a new key becomes current only after every enrolled data server confirms it holds it (the admin may override with a warning) | by itself, with the same gate | manual at install and at every rotation |

**Simplest alternative**: B, no new dependency. It makes the token, and any proxy in the path, enough to read every file.
**What goes wrong**: a data server offline during a rotation: the gate holds the new key back, or the admin overrides and
that server waits for the key, counting those files as "waiting for key", never as damaged; a restored old main
database: enrolments are invalidated and data servers rebuild; a stolen data server: revoke, then rotate the sign-in and
share secrets (rewrapping does not change data keys already copied); a compromised main server already has every key.
**Recommendation**: A, decided by the only automatic option where a stolen token or a decrypting proxy does not reveal the
master key.
**Second opinion**: a bundle sealed to a key pair the data server made at enrolment, versioned, pulled on every connect,
the data server's own key check file as the anchor, a key made current only when every data server confirms it: agrees;
it also named the documentation that has to change and that a key not yet received must not read as damage.
**Outcome**: asked 2026-12-05, answer: "Sealed to the server" (option A, the recommendation). The option's text said: keys
locked to a key pair only the copy server holds; delivered and rotated automatically; one new crypto library.
**Flagged**: `revisit-security`.

### D12: delete delay, mass-delete stop and dated database copies (OP-5, first part)

**Needs attention because**: data loss if wrong.
**Came up in**: AZ-4509, ADR-019 OP-5 and C3; blocks AZ-4514, AZ-4519.
**Decision**: rig removes replaced and deleted files after 7 days (AC-30). zxstation must keep them longer, stop on a mass
deletion, and keep database copies that can still open them, because replication repeats a deletion with its keys.

**Evidence**: `00_problem/acceptance_criteria.md` AC-27, AC-30; `restrictions.md:17`, `:38` (the desktop guard holds 200 or
more deletes); `src/shared/config/src/table.rs` (`desktop_mass_delete_threshold` 200);
`src/components/04_blobstore/src/gc_queue/mod.rs` (removal reasons `replaced`, `deleted`, `account_deleted`,
`derived_removed`); `02_task_plans/multi-machine-storage/requirements.md` T1 (30-day trash, owner), T4.
**Not verified**: disk use over a month of churn (the live data is still tiny).

| | A: 30 days; stop at 200 user files in 24 h; daily database copies kept 37 days | B: 7 days, as rig | C: 90 days |
|---|---|---|---|
| Reversible | yes: settings | yes | yes |
| If it is wrong | data loss only if a mistake goes unseen for 30 days and stays under 200 files a day | data loss: a mistake unseen for about two weeks | disk fills; copying stops |
| Standard | retention queue and the desktop guard's number | the existing default | the same, longer |
| Critical resource | none named | none named | none named |
| Automation | by itself; manual: release or keep after a stop | the same | the same |

**Simplest alternative**: no dated database copies. The delayed bytes would then be unreadable.
**What goes wrong**: zxstation's clock ahead removes early, so removals also wait while the clocks differ by more than an
hour or the database copy is behind; an empty or partial view is never a removal; an honest large cleanup trips the stop;
slow damage under 200 files a day passes the stop and is recoverable for the delay.
**Recommendation**: A, it matches the 30-day trash the owner asked for.
**Second opinion**: 30 days on zxstation's own clock (release floor 7), stop at 200 distinct user files in a rolling 24 h
(previews and transcodes not counted), a daily dump from the copy kept delay + 7 days: agrees. It adds the clock and lag
holds above, and found two defects in the drafts (AZ-4514 AC-3 against AC-6; AZ-4519 AC-1 read literally never expires a
copy).
**Outcome**: asked 2026-12-04, answer: "30 days" (option A, the recommendation). The question's text said: removals freeze
if 200 or more files vanish within 24 hours; a daily database copy is kept 37 days; all are settings.
**Flagged**: `revisit-security`: dated copies hold names and wrapped keys of deleted files and accounts for up to 37 days.

### D13: does deleting an account skip the delay on zxstation (OP-5, second part)

**Needs attention because**: irreversible erasure, against AC-27.
**Came up in**: AZ-4509, ADR-019 OP-5; blocks AZ-4514.
**Decision**: AC-27 asks that a deleted account's files are gone from the server within 15 minutes. A second server did not
exist when it was written; its delay would keep them 30 days.

**Evidence**: `00_problem/acceptance_criteria.md` AC-27; `restrictions.md:17` ("Account deletion is immediate");
`src/components/04_blobstore/src/gc_queue/mod.rs` (`account_deleted`); `02_tasks/todo/AZ-4514_removal_delay_and_mass_delete_stop.md`
AC-6; requirements T3 (proposed).

| | A: erased on zxstation within 15 minutes too | B: waits the delay like any deletion |
|---|---|---|
| Reversible | no: erased files are gone | yes during the delay |
| If it is wrong | data loss: a wrong or forged account deletion erases both copies | a deleted account's files stay readable on zxstation for 30 days |
| Standard | AC-27 as written | an exception to AC-27 |
| Critical resource | none named | none named |
| Automation | by itself; an offline zxstation erases when it returns | by itself |

**Simplest alternative**: B (one rule for every removal). It breaks AC-27.
**What goes wrong**: under A the erasure acts only on a positive sign on the copy (the account marked as being deleted, or
its audit event), never on rows merely missing, and also during a mass-delete stop. Under both, dated database copies keep
the account's names and wrapped keys until they expire.
**Recommendation**: A.
**Second opinion**: erase at once, even during a stop, on positive evidence only; an offline data server erases on
reconnect: agrees.
**Outcome**: asked 2026-12-05, answer: "Erase within 15 min" (option A, the recommendation). The option's text said: keeps
the 15-minute promise on every server; acts only on an explicit account-deleted mark; no undo for a mistaken account
deletion.
**Flagged**: `revisit-security`.

### D14: how an alarm reaches the owner (OP-6)

**Needs attention because**: an unseen alarm ends in lost data; a new connection to an outside service.
**Came up in**: AZ-4509, ADR-019 OP-6; blocks AZ-4520, AZ-4521.
**Decision**: the product bundles no monitoring or notification channel, the owner is often away, and either machine can be
off, so a machine cannot always report its own failure.

**Evidence**: `02_document/deployment/observability.md` (no monitoring stack shipped; suggested alerts);
`02_tasks/todo/AZ-4520_copy_status_and_alarms.md` (alarm list, Risk 1); `AZ-4518_database_replication_and_lag_alarm.md`
AC-2, AC-4; `src/components/07_admin/src/health.rs`, `src/server/src/root/lists.rs` (health contributors);
`00_problem/acceptance_criteria.md` AC-22.
**Not verified**: the time zxstation may be away before rig's history cap is reached; the outside service's behaviour.

| | A: optional check-in with an outside watch service | B: status page and commands only | C: a timer on zxstation that mails or notifies |
|---|---|---|---|
| Reversible | yes: configuration | yes | yes |
| If it is wrong | the service learns alarm codes, counts and timing; whoever holds the address can fake "all well" | data loss: the copy stops for weeks unseen | data loss when zxstation is off: nothing speaks |
| Standard | dead man's switch (check-in services, hosted or self-hosted) | health report | a host scheduled job of our own |
| Critical resource | none named | none named | none named |
| Automation | by itself; manual: create the checks, put each address in a secret file, send a test | manual: the owner looks | manual: set up the job and a mail account on each install |

**Simplest alternative**: B. An absent owner learns nothing, and a dead rig says nothing.
**What goes wrong**: the watch service or mail is down: nobody is told, so status shows the last successful check-in; one
address copied to the other machine would keep a dead one "green", so addresses stay per machine and outside the secret
copy of D11; a status that cannot be evaluated never reports "all well".
**Recommendation**: A.
**Second opinion**: an optional address per machine, called every minute: "all well", or a failure with alarm codes and
counts; the outside service notifies on failure or silence; unset means nothing is sent: differs from the session's first
lean (a message only when an alarm starts) in that silence also alerts. The session now recommends it for that reason.
**Outcome**: asked 2026-12-05, answer: "Outside check-in" (option A, the recommendation). The option's text said: an
optional address per machine, called every minute; the outside service alerts on alarm or silence; the owner creates the
checks once and puts each address in that machine's secret file.
**Flagged**: `revisit-security`: outbound calls from both machines to an outside service.

## Decisions of task AZ-4510 and the cumulative review of batches 158-160

### D15: the test harness changes whatever database server it is pointed at (review finding 5)

**Needs attention because**: a security finding of the cumulative review (always escalated); it touches database roles and
a developer's data.
**Came up in**: cumulative review of batches 158-160, finding 5 (`_docs/03_implementation/cumulative_review_batches_158-160_loop1_report.md`).
**Decision**: the shared test harness turns `fsync` and `full_page_writes` off with `ALTER SYSTEM` (persistent) and resets the
two application roles' passwords to a value published in the repository, on whatever server `DATABASE_URL` names. Nothing
checks that it is a throwaway test server. Pointed at a development or shared server by mistake, it silently weakens that
server's crash safety and its role passwords.

**Evidence**: `src/shared/testdb/src/cluster.rs:17` (the test password), `:105-118` (roles, `relax_durability`), `:124-155`;
`src/shared/db/src/tests/support.rs:125-131` (the same role reset for the sc_db tests); `.github/workflows/ci.yml:30-43` and
four more jobs (service containers, database `postgres` only, no server flags possible); `scripts/ci/README.md:18-19` (local
test container on host port 5432) against `deploy/compose/compose.dev.yml:87-98` (the dev stack's database, same host port);
`_docs/02_document/tests/test_time_analysis.md:63-72` (why the switch lives in the harness: about 0.9 s per checkpoint, 1,700
per run). The local test server holds, besides test databases, only `postgres` and a leftover `sunnycloud_lint`.
**Not verified**: the cost of the guard's query (estimated well under 1 ms per test process).

| | A: refuse a server that holds other databases | B: an opt-in variable | C: server flags instead of `ALTER SYSTEM` |
|---|---|---|---|
| Reversible | yes: test code only | yes | yes |
| If it is wrong | as today (a server with no other database is still changed) | the variable left in a shell profile protects nothing | the role reset and the database sweep stay unguarded |
| Standard | common harness practice (refuse a non-test database) | common | the documented PostgreSQL way |
| Test time | about 1 ms more per test process | 0 | 0 locally; a `psql` step in five CI jobs |
| Automation | by itself: setup reads `pg_database` and refuses, naming the other databases | manual: the variable in five CI jobs, every developer's shell, the docs | manual: a flag on every local container, five CI steps |

**Simplest alternative**: B. It records the developer's intent, not what the server is, and adds a manual step everywhere.
**What goes wrong → what happens**: a misconfigured `DATABASE_URL` (the dev stack and the README test container share host
port 5432): today the server is changed with no message; with A the tests fail at setup and nothing is changed. CI: passes
unchanged. A server switched before the fix keeps `fsync` off until `ALTER SYSTEM RESET fsync, full_page_writes` is run once.
**Recommendation**: A, decided by automation (no manual step) and because it also covers the password reset.
**Second opinion**: A (it proposed it): differs from the session's first drafts (B or C) in mechanism; the session now
recommends A for that reason.
**Outcome**: asked 2026-12-05, answer: "Refuse non-test servers" (option A, the recommendation). Implemented in batch 162: `src/shared/db/src/test_server.rs` (feature `test-server-guard`), called by `sc_testdb`, the `sc_db` tests and the observability db test before they change anything. The local test server's leftover `sunnycloud_lint` (an empty migrated schema) was dropped with the owner's OK (2026-12-06).

### D16: which database role creates and removes the data servers' replication logins and slots (review finding 2)

**Needs attention because**: database roles and grants (always asked); a wrong choice can hand the API process the right to
change the schema or switch off row-level security, which ADR-014 promises it never has.
**Came up in**: cumulative review of batches 158-160, finding 2; flagged open and High in AZ-4510 (`:124`) and AZ-4511 (`:149`);
blocks AZ-4511 and AZ-4518.
**Decision**: enrolment is automatic (D9), so the running API must create a replication login with a fresh password and a
slot for each data server, and drop both on revoke. Today both application roles are `NOCREATEROLE NOREPLICATION`
(`deploy/postgres/initdb.d/10-roles.sh:51,54`); the API role has DML only (ADR-014 `:23`).

**Evidence**: ADR-014 `:23`, `:42`; ADR-019 `:60-61`, `:102`; port `src/contracts/src/data_server/replication.rs:29-38`;
AZ-4511 AC-5, AZ-4518 AC-3, AC-7, AC-9; the precedent `src/migrations/20261105100000_create_audit_log_table.up.sql:30-49`
(SECURITY DEFINER, fixed `search_path`, `GRANT EXECUTE` to `sunnycloud`); the start check `src/shared/db/src/roles.rs:41-56`;
role creation `10-roles.sh`, `scripts/ci/ensure-db-roles.sh`, `src/shared/testdb/src/cluster.rs:106`; Compose `deploy/compose.yml:113-120`.
**Not verified**: the exact PostgreSQL 18 rules (believed: since PG 16 a CREATEROLE role may alter or drop only roles it has
ADMIN OPTION on; creating a REPLICATION role needs REPLICATION itself; slot functions need REPLICATION). The first test against
the real roles proves them. How `pg_hba` admits replication on an existing volume (AZ-4518).

| | A: the migrator gets the rights and owns the functions | B: a new role with only these rights owns the functions | C: the API role gets the rights |
|---|---|---|---|
| Reversible | yes: roles and functions on the server | yes | yes |
| If it is wrong | a bug in a function (dynamic `CREATE ROLE` SQL) runs as the schema owner: full DDL, row-level security off, audit log editable | a bug reaches only the replication logins and slots this role made: a data server must rebuild, or a stray login usable only through an enrolled tunnel | an SQL injection creates logins and drops any slot at will; breaks ADR-014 |
| Standard | the `audit_log_purge` pattern | the same pattern, narrower owner; PostgreSQL 16+ ADMIN OPTION containment | none |
| Critical resource | none named | none named | none named |
| Automation | by itself after a one-shot superuser step at deploy (a Compose service before `migrate`) | the same one-shot step (also creates the role) | the same one-shot step |

**Simplest alternative**: A (no new role, the existing precedent). It lost because its functions would run as the schema owner.
**What goes wrong → what happens**

| who or what is wrong | A | B | C |
|---|---|---|---|
| a bug in a function's dynamic SQL | full DDL for the API (ADR-014 broken) | only replication logins and slots | not applicable: the API holds the rights anyway |
| an SQL injection in the API | can call the functions; with a bug, DDL | can call the functions for any id: a data server rebuilds | creates logins at will: a full database copy can leak |
| the deploy step is skipped on an existing volume | enrolment refused cleanly, nothing leaks | the same | the same |
| a restore into a fresh volume | functions keep their owner | the role must be in `10-roles.sh`, or the restore leaves the functions without it | — |

**Recommendation**: B, decided by safety: a wrong A or C can leak or forge data; B cannot.
**Second opinion**: B (it proposed it): differs from the session's first lean (A) in the owner of the functions; the session
now recommends B for that reason. It also found, independent of this choice, that the API role's INSERT on `data_servers`
lets an SQL injection set system scope and insert an "enrolled" row with its own token hash and public key; the running API
would then seal the key ring to it. Recorded as a flagged concern in AZ-4511 (`revisit-security`).
**Outcome**: asked 2026-12-05, answer: "New narrow role" (option B, the recommendation). Built by AZ-4518; ADR-019's amendment of ADR-014 names the role.
**Flagged**: `revisit-security`.

### D17: the sealing construction for the key ring and secrets sent to a data server (AZ-4538)

**Needs attention because**: keys and cryptography (always asked); a weak choice leaks the master key ring, and through it
every stored file whose bytes crossed the TLS-ending proxy, and that leak cannot be undone.
**Came up in**: batch 162, AZ-4512 worker stop: the `age` crate named as an example in D11 deprecates X25519 sealing in
0.13.0 (2026-12-01, its CHANGELOG "Deprecated") in favour of its post-quantum `age::pq`; 0.12.1 costs about 80 crates.
**Decision**: D11 fixed that the ring is sealed to the data server's own key pair; the card's option text said "X25519, e.g.
the age format" (`:348`). Which construction, and whether it resists a future quantum computer, was not chosen.

**Evidence**: D11 card `:299-365`; `src/contracts/src/blobstore/keys.rs:86,111` and `src/contracts/src/data_server/model.rs:41-44`
(32-byte shapes, no implementation yet); migration `20261205100000` `:51` (`octet_length(public_key) = 32`);
`_docs/02_tasks/todo/AZ-4511_data_server_enrolment.md:22,35`; `AZ-4517:32`; trial T4 (a CDN proxy ends TLS, so sealed
bundles and stored file bytes cross it); `_docs/05_security/security_report.md:71` (harvest now, decrypt later named as the
real long-term crypto risk); age 0.13 `src/native/pq.rs:30` uses `hpke::kem::XWingRejectNonContrib`; `hpke` 0.15.2
README `:129-134` (no paid audit; reviewed by Cloudflare at 0.8).
**Not verified**: new crate counts are read from registry manifests, not from a resolved Cargo.lock.

| | A: HPKE with X-Wing (ML-KEM-768 + X25519) | B: HPKE with X25519 only | C: the `age` crate, `age::pq` |
|---|---|---|---|
| Reversible | the key exchange needs a new key pair on every data server; cipher and layout change in a release | the same; moving to post-quantum later needs a new key pair everywhere | the same as A |
| If it is wrong | a bug in one half is covered by the other | a recorded bundle opened by a future quantum computer leaks the ring and every file that crossed the proxy | as A |
| Standard | RFC 9180 HPKE; X-Wing per draft-ietf-hpke-pq-03; the suite `age::pq` uses | RFC 9180 HPKE | the age format, same suite as A |
| New crates | about 11 (`hpke` 0.15.2 and the ML-KEM chain) | 2 | about 50 (i18n, fluent, rust-embed, toml 0.5, nom 8, scrypt, p521) |
| Contract change | public key 1,216 bytes instead of 32 (contracts, migration, docs; nothing built on it yet) | none | as A, keys as Bech32 text |
| Automation | by itself: key pair at join, sealed on every connect | the same | the same |

**Simplest alternative**: B. It keeps the 32-byte shapes but leaves the record-now, decrypt-later risk on the ring, which
cannot be undone later (old key ids are never removed; recorded bundles stay recorded).
**What goes wrong → what happens**: a library or draft change: an exact pin and one release on both roles keep them in step;
a mismatch rejects bundles and the data server keeps its keys ("waiting for key"), a delay, never a leak. A passive
attacker at the proxy sees only sealed bytes (all options). An active attacker at the proxy is not stopped by any of them:
it can swap the public key at join, and HPKE base mode does not prove the bundle came from the main server; flagged in
AZ-4538 (`revisit-security`): a signature of the main server on each bundle (ed25519-dalek, already in the tree).
**Recommendation**: A, decided by safety: B can leak irreversibly; A and C protect the same way and A is far smaller.
**Second opinion**: A (it proposed it), with the version bound inside the seal (`info`: label, data server id, bundle
version) so an older bundle cannot be replayed; agrees with the session's lean between A and C.
**Outcome**: asked 2026-12-06, answer: "Hybrid post-quantum" (option A, the recommendation). Built in AZ-4538 (with the contract change to a 1,216-byte public key) and used by AZ-4511.
**Flagged**: `revisit-security`.

## Decisions of task AZ-4511

### D18: what stops an SQL injection in the API from enrolling a data server of its own (AZ-4511 flagged row)

**Needs attention because**: database roles and grants, and tagged `revisit-security`: a wrong choice hands the master
key ring and a replication password to an attacker, which cannot be undone.
**Came up in**: the second opinion on D16 (an injection takes system scope with `set_config` and inserts an "enrolled"
`data_servers` row); recorded open, High, in `AZ-4511_data_server_enrolment.md` Flagged concerns.
**Decision**: whether AZ-4511 adds a guard specific to `data_servers` (no direct write grant, SECURITY DEFINER functions),
or the risk is handled for SQL injection as a whole.

**Evidence**: the scope settings are custom variables any role may set (`src/shared/db/src/scope.rs:19,22`), so row
policies stop a forgotten `WHERE`, not an injection. `invites` has no row policy and the API role may insert it
(`20261105110000_create_identity_tables.up.sql:106-126,163-166,185`; `grants_role` may be `admin`), and `sessions` and
`accounts` are writable (`:185`, `20261105090000…up.sql:12`). So an injection can already forge an administrator and
then add and join a data server through the real admin page and join route; a SECURITY DEFINER `add`/`join` stays
callable by the API role. ADR-014 `:42` says "an SQL injection is limited to DML under the current scope's policy":
true of DDL, but scope is not a limit. With sqlx 0.9 (`src/Cargo.toml:59`) the only way to run SQL text that is not a
compile-time constant is `AssertSqlSafe`; production uses: `src/shared/db/src/tx.rs:89` (savepoint names from a
counter) and `src/components/08_media_jobs/src/derived_access_repo.rs:160,166` (constant EXPLAIN probes); no production
`raw_sql`. Gate pattern: `scripts/ci/check-db-gates.sh`, `scripts/ci/run-system-allowlist.txt`.
**Not verified**: whether a route in component 11 builds SQL text by another path (a grep found none).

| | A: a CI gate on dynamic SQL, class-wide | B: SECURITY DEFINER enrolment functions, no write grant on `data_servers` | C: no change |
|---|---|---|---|
| What it does | `check-db-gates.sh` fails on `AssertSqlSafe` outside `sc_db`, the test harness, tests and a short reviewed allowlist; ADR-014 `:42` corrected; the AZ-4511 row closed as superseded | `data_servers` rows written only through functions owned by another role that check the join code and the state machine | the row stays open |
| Reversible | yes (a script and doc text; no schema) | costly (migration, functions, down migration, Rust through functions) | yes |
| If it is wrong | a reviewed exception lets an injection in: everything the API role reaches, as today | the forged-administrator path stays open: the same loss | an injection anywhere is a full compromise, including the key ring |
| Standard | static SQL with bound parameters; sqlx's own safe-SQL typing; this project's grep gates | the `audit_log_purge` pattern of this codebase | - |
| Cost | about 15 lines of script, one allowlist file, doc text | an owner role or migrator-owned functions, migration pair, tests | 0 |
| Automation | by itself, in CI | by itself | - |

**Simplest alternative**: B was the candidate fix in the spec; it does not close the hole (forged administrator).
**What goes wrong → what happens**: a future `AssertSqlSafe(format!(…input…))` fails CI until a reviewer allowlists it;
a sqlx rename of `AssertSqlSafe` would make the gate pass on zero hits, so the gate also fails when the known `sc_db`
site is not found. Code execution in the API container is unchanged by any option (it holds the master key file).
**Recommendation**: A, decided by safety: it blocks the cause for every table; B costs more and leaves the same path.
**Second opinion**: proposed A independently (the session's earlier lean was B, from the spec's candidate fix); it
found the forged-administrator path that makes B insufficient. Citations checked.
**Outcome**: asked 2026-12-06, answer: "CI gate on dynamic SQL" (option A, the recommendation). The gate, the ADR-014 correction and the closing of AZ-4511's row are built in batch 163 (commit bb72bd0), `.leak()` added after the cumulative review; AZ-4511 keeps today's grants.
**Flagged**: `revisit-security`.

## Decisions of the cumulative review of batches 161-163

### D19: who seals the data server's bundle, makes its key pair and checks its public key (review finding 2)

**Needs attention because**: cryptography and an architecture finding (always asked); a contract change of
`KeyringTransfer` (AZ-4538, still `draft`).
**Came up in**: cumulative review of batches 161-163. 21 may not depend on 04 in shipped code
(`scripts/ci/layering.py:108`), yet AZ-4511 has 21 call `generate_recipient_key_pair` and validate a public key (no port
offers either), and AZ-4540 has 21 seal an outer bundle with the same D17 suite around 04's `SealedRing`.
**Evidence**: `src/contracts/src/blobstore/keys.rs:112-128` (port); `src/components/04_blobstore/src/keyring/sealed.rs:30`
(fixed `info`, so the inner ring alone is replayable), `:46` (key pair); `AZ-4538:16` (04 seals the ring, 21 carries
bytes); `AZ-4540` Scope "Bundle"; `AZ-4511:22,32`; D17 second opinion (`info` binds data server id and version).
Nothing is deployed and AZ-4521 (wiring) is not built, so the format is free to change.

| | A: one seal in 04 | B: a second seal in 21 | C: a shared sealing crate |
|---|---|---|---|
| What it does | `seal_ring` takes a context (data server id, bundle version, bound in `info`) and 21's opaque extra bytes (password, fingerprint, later takeover secrets); `install_sealed_ring` returns the held key ids and the extra bytes; two stateless port methods make a key pair and check a public key; `hpke` banned outside 04 by `layering.py` | 21 adds `hpke` and seals an outer bundle around 04's `SealedRing`, makes and checks key pairs itself | a new crate used by 04 and 21 |
| Reversible | yes (nothing deployed) | yes | yes |
| If it is wrong | one seal to fix; replay stopped by the construction | two implementations must match byte for byte; a drift shows only as rejected bundles; the inner ring stays replayable on its own | as A, one more crate |
| Standard | RFC 9180 HPKE with application context in `info` | same suite twice | as A |
| Cost | port change, about 40 lines in 04, test call sites; one `layering.py` line | two seals per bundle, duplicated key handling | a crate, a layering entry, the double seal |
| Automation | by itself; CI keeps a second implementation out | by itself | by itself |

**Simplest alternative**: B needs no contract change, but it is a parallel implementation on the master-key path.
**What goes wrong → what happens**: a bug in 21's handling of its extra bytes after 04 installed: keys stay (genuine,
anchored), the version is not stored, the next connect retries; 21 parses its bytes before persisting anything. A format
mismatch between releases: rejected, the data server keeps its keys (a delay, never a leak). An active proxy swapping the
public key at join: not stopped by any option (`revisit-security` row of AZ-4538; a signature would land in the one seal).
**Recommendation**: A, decided by safety and "one canonical path".
**Second opinion**: proposed A independently, including the `layering.py` ban. Citations checked.
**Outcome**: asked 2026-12-06, answer: "One seal in 04" (option A, the recommendation). Built in batch 164 with AZ-4540: `KeyringTransfer` v2.
**Flagged**: `revisit-security`.

### D20: when keys installed on a data server take effect, and what it confirms (review finding 3)

**Needs attention because**: key handling (always asked); it changes a `KeyringTransfer` invariant ("new keys are
loaded at the next start").
**Came up in**: cumulative review of batches 161-163. 04 loads its ring once (`OnceLock`, `keyring/mod.rs:48`); a
data server confirms key ids right after an install (AZ-4540), which opens the rotation gate although the running
process cannot use them until a restart; a fresh data server's first start has no key check, so loading fails before
its first install; AZ-4521 AC-4 expects a new server to start copying with nothing done by hand; whether the data
server can restart itself is open (`AZ-4517:137`); AZ-4513 AC-6 counts a file "as soon as the key arrives".
**Evidence**: `keyring-transfer.md:41`, `src/contracts/src/blobstore/keys.rs:121` (load at next start);
`keyring/ring.rs` `load_folder` (`FileMissing` without key check); `src/contracts/src/data_server/keys.rs:60` (confirm).

| | A: reload in place after an install | B: restart after an install | C: confirm loaded ids, wait for a restart |
|---|---|---|---|
| What it does | after its commit, the install re-reads the committed key folder with the start's own loader and swaps the ring (a swappable `Arc` instead of `OnceLock`); it returns, and 21 confirms, the ids now loaded; a data server's start fetches its bundle before needing keys; with the main server unreachable on a fresh server, `FileMissing` means "retry" | confirm loaded ids; after an install that added ids the process exits and the service manager restarts it | confirm loaded ids only; the gate stays closed until someone restarts the data server or overrides |
| Reversible | yes (no disk format change) | yes | yes |
| If it is wrong | a reload failure keeps the old verified ring and confirms nothing: the gate holds the rotation | a restart loop if the key still does not load; depends on an open question (`AZ-4517:137`) | a manual step on every rotation, against AZ-4521 AC-4/AC-5 |
| Standard | hot reload of a read-mostly value after an atomic commit (as daemons reload certificates) | process restart | - |
| Cost | 04: the ring field and about six reads, one reload step under the install lock, two tests; 21/12: confirm the returned ids, fetch before copying | a restart path in 12 and the install | none in code; operator work |
| Automation | by itself | by itself if self-restart works | manual |

**Simplest alternative**: C, which leaves a manual step on every rotation.
**What goes wrong → what happens**: a crash after the key check, before the swap: the next start loads the new set and
the next connect confirms it. A lost confirmation: the gate stays closed, the next connect confirms again. A bug
that confirms the disk view instead of the loaded one: today's gap (files "waiting for key" until restart, never damage);
a test pins `holds_key(new id)` right after the install.
**Recommendation**: A, decided by automation (no manual step, no restart dependency) at small cost.
**Second opinion**: proposed A independently; it named the reload-failure rule (keep the old ring) as an explicit
choice, which A adopts. Citations checked.
**Outcome**: asked 2026-12-06, answer: "Reload in place" (option A, the recommendation). Built in batch 164 with AZ-4540.

### D21: when a data server's replication password changes (review finding 4)

**Needs attention because**: a secret and the database replication path (always asked); it changes a settled rule
(cumulative review 158-160, finding 3: "a fresh password at each re-seal").
**Came up in**: cumulative review of batches 161-163. Each bundle fetch calls `ReplicationAccess::create`, which sets a
new password on the login at once; the data server may then refuse the bundle (older version, unanchored key, damaged
bytes, failed write) or the reply may be lost, and it keeps the old password: replication fails, on every retry in the
refusal case.
**Evidence**: `ports.md:53`, `src/contracts/src/data_server/replication.rs:41-42` ("a second call replaces the
password"), ADR-019 `:61`, `AZ-4540` Scope "Bundle" and AC-2; `keys.rs:61-66` (confirm carries no password state);
AZ-4518 `:30-31` (the D16 functions take a SCRAM verifier made in Rust), AC-3, AC-9; AZ-4511 AC-5.

| | A: stage, apply on confirm | B: a password derived from a main-server secret | C: as planned |
|---|---|---|---|
| What it does | the seal makes a fresh password and keeps only its SCRAM verifier as pending with the bundle version (no password stored); `confirm(version)` applies that verifier to the login through a re-password-only D16 function (refuses an absent login, so a revoked server is not revived) and answers "live"; the data server switches to the new password only on "live" | every seal yields the same password from HKDF over a main-server secret and the data server id | re-password at every seal |
| Reversible | yes (one additive migration: pending verifier, live version) | costly (a new secret to keep) | - |
| If it is wrong | worst case a stale version applied: a replication delay the lag alarm reports, never a leak; a verifier cannot log in | the main server can rebuild every password: a stored secret in practice | a refused bundle or lost reply is a replication outage |
| Standard | two-phase credential rotation (stage, commit on acknowledgement) | own derivation scheme | - |
| Cost | migration, the port split (create without password; set verifier), confirm returns live, a pending password file on the data server, the switch in the run loop | a secret, its storage and rotation | 0 |
| Automation | by itself | by itself | by itself, but fails |

**Simplest alternative**: re-password only when the data server holds no confirmed password: smaller window, same gap.
**What goes wrong → what happens**: a lost confirm request: nothing applied, old password still valid. A lost confirm
reply: new password live, data server still on the old one; the running connection survives (PostgreSQL), a reconnect
fails until the data server re-confirms (it re-confirms a pending version at start and on retry); the lag alarm reports
a long gap. Two seals race: the pending version is overwritten, `confirm` of the older one answers "not live" and the
data server keeps its password. Revoke during confirm: the re-password-only function refuses an absent login; revoke
clears the pending verifier. Side note for AZ-4518: the certificate fingerprint in the bundle has the same ordering
problem at a certificate renewal (carry both during a renewal).
**Recommendation**: A, decided by safety: a key-bundle problem must not become a database-replication outage, and no
password is stored.
**Second opinion**: proposed A independently (the session leaned between A and "re-password on demand"; the second
opinion showed the latter keeps the gap). Citations checked.
**Outcome**: asked 2026-12-06, answer: "Apply on confirm" (option A, the recommendation). Built in batch 164 with AZ-4540 (21 side, migration, port split); AZ-4518 implements the re-password function.

### D22: where a data server keeps what it holds, and how it learns of new files (AZ-4513 planning)

**Needs attention because**: not by the criteria (no cryptography, secret or irreversible step; the simplest option
adds nothing new). Settled by the parent and recorded so it can be revisited.
**Came up in**: batch 166 planning. ADR-019 `:62` keeps the data server's bookkeeping on the data server, never only
in the replicated database, but names no medium; its replica is read-only (a physical replica cannot hold a writable
database). AZ-4513's flagged row asks how a data server learns of new files.
**Evidence**: `contracts::StoredBlobs` (`stored_len`, `offer` installs atomically and durably, `KeyNotHeld`);
`WantedBlob::master_key_id`; `KeyringTransfer` reload (D20, `holds_key` after an install); AZ-4513 Constraints ("the
interval is configuration"), `coderule.md` (no polling between a server and its web or mobile clients).

| | A: the volume is the record | B: a second writable database on the data server | C: an embedded file database |
|---|---|---|---|
| What it does | a file is held when 04's `stored_len` finds it (only a verified `offer` installs it); a cut transfer keeps its received ranges in a staging folder keyed by blob id; "waiting for key" is the wanted list's key id missing from the loaded ring, so it is never fetched until the key arrives; the copy step runs on a configured interval of the run loop (AZ-4521) | a second PostgreSQL cluster holds the held set and progress | SQLite (or similar) beside the volume |
| If it is wrong | a held list that disagrees with the disk cannot happen (one source of truth) | two truths to reconcile; a new service to run | a new dependency and file format |
| Cost | none new | a cluster, its setup and backups | a crate, its schema and migrations |

**Outcome**: A, settled by the parent 2026-12-06 (simplest, one canonical path: 04's stored-form operations). AZ-4514
keeps its removal bookkeeping (since when a removal waits, freeze state) as files in the same owner-only manner. A
notice over the link instead of an interval can come later without changing A.

### D23: how a data server knows a removed file's account and kind (AZ-4514 planning)

**Needs attention because**: not by the criteria. Every failure mode of the chosen option errs towards keeping a copy
longer (a privacy delay, or a false mass-delete stop), never towards erasing one; the erasure rule itself is D13.
Settled by the parent session and recorded so it can be revisited.
**Came up in**: batch 167 planning. AZ-4514 AC-3 (previews and transcodes not counted) and AC-6 (a deleted account's
copies erased within 15 minutes, also by a data server that reconnects later) need, for a file the main server no longer
keeps, its account and whether it was a preview or transcode.
**Evidence**: once the main server sweeps a file nothing in the replica links it to an account or a kind: the sweeper
deletes the `blobs` row with its `account_id` and the `blob_gc` reason (`04_blobstore/src/gc_sweeper/sweep_repo.rs`,
cascade in `20261106120000_create_blob_tables.up.sql`), every 5 minutes (`gc_interval`); a preview's `derived` row goes in
the transaction that queues its file (`08_media_jobs/src/job_repo.rs` `remove_orphan_derived`); finalizing an account
deletion deletes the `accounts` row (`01_identity/src/accounts.rs` `finalize_deletion`), leaving the `account_deleted`
audit row (kept at least 90 days, `20261130100000_clamp_audit_log_purge.up.sql`); the stored file's header carries neither
(`04_blobstore/src/header.rs`).

| | A: the data server records account and kind when it installs a copy | B: a removal record table on the main server | C: classify from the replica when a file is first seen gone |
|---|---|---|---|
| What it does | the copy engine's record query also returns `account_id` and whether the file is a preview or transcode; after `offer` installs, one line (blob id, kind) is appended to an owner-only file per account on the data server; copies installed earlier are filled in from the replica while their row exists | the sweeper writes (blob id, account, reason, time) as it removes rows, kept N days; data servers read it from the replica | no new state |
| If it is wrong | a missing line turns an erasure into the 30-day delay; a wrong kind miscounts the stop | a data server offline longer than N loses both facts | works only while a row lingers (about one sweep): an offline or slow data server cannot erase on reconnect, and previews count, so media cleanups trip false stops |
| Cost | 21 only, plus two 04 stored-form operations (list held ids, remove a held copy); about 40 bytes per held file | a migration, a sweeper change and a retention janitor in 04; data server bookkeeping in the replicated database (against ADR-019) | none, but AC-3 and AC-6 are not met |

**Simplest alternative**: C, rejected because it does not meet AC-3 and AC-6 as the owner decided them (D12, D13).
**Second opinion**: an independent agent, given the situation, code and docs but not these options, proposed A and
rejected B and C for the reasons above.
**Outcome**: A, settled by the parent session 2026-12-06. An account counts as marked when its row is `deleting`, or when
its row is gone and an `account_deleted` audit row names it; an audit row naming a live account that is not `deleting`
is ignored (the API role can insert audit rows). Nothing is ever erased because rows are merely missing. A data server
offline longer than the audit retention falls back to AC-7: the account's copies wait the delay.

### D24: where the replication admin role's functions are created and kept up to date (AZ-4518 rebuild, 2026-12-18)

**Settled by** ADR-019 (`_docs/02_document/adr/019_standby-data-server-with-manual-takeover.md:102`: "The role is set up by an
automatic step at deploy that uses the database superuser password, before `migrate`") and D16's automation row (this file,
line 526: "a Compose service before `migrate`"). Not asked: a settled line, no new guarantee.

**What follows from it**: the SECURITY DEFINER functions are owned by `sunnycloud_replication_admin`, and the migrator cannot
hand a function to a role it cannot `SET ROLE` to (the reverted migration 20261218100000 failed in CI on this). So the same
superuser step creates them: one idempotent file `deploy/postgres/replication-admin.sql` (role, schema `sc_replication` owned
by the role, the four functions with `CREATE OR REPLACE`, `SET search_path = pg_catalog, pg_temp`, every name qualified,
`REVOKE ... FROM PUBLIC`, `GRANT USAGE`/`EXECUTE` to `sunnycloud`). Its callers: `10-roles.sh` (empty volume), a one-shot
Compose service that `migrate` waits for (existing volumes, every deploy), `scripts/ci/ensure-db-roles.sh` (CI), and
`src/shared/testdb/src/cluster.rs` (test template, part of its hash). No migration names the role.

**Small choices inside it** (no new privilege): the sweep takes the enrolled ids from the API (`sweep(keep uuid[])`) instead
of a grant on `data_servers`; an API that holds the role's EXECUTE can already remove any login, so the list adds no power.
Removal terminates walsenders with `pg_terminate_backend(pid, timeout)` and the functions run with
`createrole_self_grant = 'inherit'` so the role holds its logins' privileges; one test against the real roles proves the
PostgreSQL 16+ rules (the spec's named exception to the no-infrastructure-tests direction). The start check also refuses an
API role that is a member of the replication admin role.

**Second opinion** (independent, Opus, 2026-12-18): agrees on the mechanism; it raised the termination rule, the shared test
cluster (one database's sweep must not drop another's logins), a standby skipping the step (`pg_is_in_recovery()`), and that
rolling the new step out on rig needs the owner's OK (spec). AZ-4521 AC-2 says "no new service"; its check is "no
difference in required steps", which an automatic one-shot meets, and ADR-019 names the step.

### D25 (2026-12-18): how the database admits replication, and how a revoke closes a tunnel (AZ-4518)

**Settles**: the open point at the end of D16 ("How `pg_hba` admits replication on an existing volume"), and AC-9's
mechanism. Label: safe to accept unread (standard PostgreSQL configuration, reversible by a deploy, nothing new to run);
an independent second opinion (Opus, read-only, given the situation without these options) proposed the same design.

**Decision**:
- The client authentication rules live in the repository, `deploy/postgres/pg_hba.conf`, mounted read-only and named by
  `-c hba_file=...` on the `db` command line, so every start of an existing volume reads them; no initdb step, no
  operator step. Rules, first match wins: local connections as the image gives them; `hostssl replication /^ds_repl_
  172.29.0.2/32 scram-sha-256` (only the API's fixed backend address, `deploy/compose.yml:194`, only over TLS, only the
  per-data-server logins); every other replication connection rejected; a `ds_repl_` login rejected for any ordinary or
  logical session; everything else as today (`host all all all scram-sha-256`). AC-7: with no data server no login
  matches, and no other user can replicate over the network.
- TLS for those connections comes with the certificate part of AZ-4518 (`ssl=on`, key and certificate made once by a
  one-shot step in a small volume; a Compose secret cannot give the key the 0600 postgres ownership PostgreSQL demands).
  Until then `hostssl` admits nothing, which is the safe state. The application's own connections are unchanged: sqlx is
  built with `tls-none` (`src/shared/db/Cargo.toml:15`).
- A revoke closes an open tunnel without a watch or a registry: `revoke` commits the row as revoked first (the token is
  refused from then on, so no new tunnel opens), then `remove_login` ends the login's backends; PostgreSQL closes their
  sockets and the tunnel ends both directions on end-of-stream from either side (which AC-5 needs anyway). The sweep is
  the retry path. An in-process cancel by data server id is added only if the real-host check of AC-9 shows a case this
  misses (database unreachable during the revoke).

**The certificate (settled 2026-12-18, batch 252)**: libpq cannot pin a certificate fingerprint (found by the second
opinion); the standby checks the server with `sslrootcert` and `sslmode=verify-ca`. So the sealed bundle carries the
certificates themselves, not a fingerprint: bundle extra format 2 holds a list of PEM certificates (two while a renewal
is under way), read from the certificate folder at each seal (`DatabaseCertificates`); the reader still takes format 1
and drops its fingerprint. Same guarantee as the scope's fingerprint (the standby trusts exactly the main database's
certificate, delivered sealed to it), with the mechanism libpq offers. The one-shot `db-tls` makes an EC P-256 key and a
self-signed ten-year certificate once (key: volume `db_tls_key`, db only, uid 999, 0600; certificate: volume `db_certs`,
db and later the API).

**Not covered**: the MVP stack runs the API as a host process (`deploy/compose/compose.mvp.yml`), so its address is the
Docker gateway; data servers are supported on the release and rig stacks only until that stack gets its own address rule.

### D26 (2026-12-18): where the data server's standby runs and who rebuilds it (AZ-4518 part D)

**Chosen by the owner** ("One container (Recommended)"), after an independent second opinion that proposed the same.

The data server's image is built on the pinned `postgres:18-trixie` image (the main database's digest), and the data
server process starts the standby as its own child process under the same account. The standby reads the replication
password (through a `passfile` the process writes from `replication_password`) and `db_certificates.pem` straight from
the private state folder; libpq reads both again at each connection, so a new password or certificate needs no reload.
The standby listens on a private socket only (`listen_addresses=''`), so only the data server's account reaches the
copy (AC-3), and a hot standby refuses writes (AC-6).

The data server's run loop decides, in tested Rust over a port: start the standby; take the first base copy
(`pg_basebackup -X stream -C -S <slot> --checkpoint=fast` into a new folder, renamed in place, AC-8); and, when the
standby has not streamed for a while, probe the slot over the tunnel (`READ_REPLICATION_SLOT`): a slot that is absent
or invalidated past `max_slot_wal_keep_size` means a rebuild (AC-4), which drops the dead slot
(`DROP_REPLICATION_SLOT`) and takes a fresh base copy. A present slot never does (a physical slot's history moves on
only when the standby confirms it; review of batch 254), and an unreachable main server never rebuilds. Whether PG18's
`READ_REPLICATION_SLOT` shows an invalidated slot is checked in AC-4's manual run with a small cap.

**Rejected**: a separate standby container. The data server process cannot restart another container without
root-like access to the engine, so the rebuild would be a shell loop on a marker file (not unit-testable), with a shared
folder and matching user ids.

**Costs accepted**: the data server role has its own image, pinned like the main database, and the major versions must
match. A replication login drops and creates its own slot on the normal path; any replication login can already drop
any slot (revisit-security, AZ-4518 flagged concerns). A rebuild briefly needs about twice the database's disk.
