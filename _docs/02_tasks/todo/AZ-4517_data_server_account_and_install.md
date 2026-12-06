# Install the data server on zxstation under its own account

**Task**: AZ-4517_data_server_account_and_install
**Name**: Data server installation and isolation
**Description**: A Linux terminal install that asks for the disk and the space, enrols itself with a join code from the admin page, runs the data server under its own system account where no other account can read its keys and database, and receives everything needed to serve the site sealed over the link
**Complexity**: 5 points
**Dependencies**: AZ-4509_takeover_design_decisions
**Component**: deploy (data server)
**Tracker**: AZ-4517
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-6; requirements E2 (zxstation holds the master key and what it needs to serve), R3 (the installer asks which disk or folder and how much space; Linux terminal) and R4 (zxstation's 1.8 TB disk is used). Decision D10 of task AZ-4509 (close the gap of S1-6) on the data server side.

## Problem

zxstation is a development machine where several accounts and tools work. It is to hold the master key and a readable database. Today every login account there is an administrator and a member of the shared rootful Docker engine, which reads any file of the host without a password (trial T1). The owner chose to close that gap (D10) and wants no manual script or hand-copied token or key for operators (D9, D11).

## Outcome

- The data server has its own system account, storage and start at boot, and does not run on the shared rootful Docker engine.
- No account but its own and the administrator's can read its keys, token or database.
- It enrols itself with a one-time join code and receives the key ring, the key check file and the takeover secrets sealed to its own key pair (D9, D11); nobody copies a key, secret or token by hand.
- A takeover would find the key, secrets, settings and the matching release already there.
- The same install serves any further data server; nothing in it is specific to zxstation except the owner's answers.

## Scope

### Included
- Install and uninstall instructions and script for a Linux terminal.
- Questions: the disk or folder and the space the data server may use (R3); the main server's web address; optionally an address setting that points it at a private path instead (D8); the join code shown on the admin page (D9).
- The data server under its own system account, with a rootless container engine of that account or native services (both meet trial T1), never on the shared rootful engine (D10); start at boot without a login.
- Enrolment hand-over: setup stores the join code for the release's first start, readable by the data server's account only, and removes it once used. It creates the places, owned by that account and readable by it only, where the release in its data-server role keeps its key pair (HPKE X-Wing, D17) (not on the disk that holds the files), its token and the keys and secrets it receives sealed (D9, D11). The rules are tasks AZ-4511's (enrolment) and AZ-4540's (keys); the first-start exchange and the fetch on every connect are wired in task AZ-4521.
- A check that lists anything missing for a takeover.
- Re-enrolment after a revoke or a restore of an older main database: setup runs again with a new join code and keeps the disk and space answers.
- The list of owner and root steps of D10 below, written into the install documentation.

### Excluded
- Database replication setup and its first base copy (task AZ-4518), the switch (task AZ-4522), Windows and macOS installers, preparing or erasing a disk without the owner's word.
- Moving the other projects' containers and the development tooling to per-user engines beyond what the root steps list (owner's work).

## Acceptance Criteria

**AC-1: The two questions (R3, R4)**
Given a Linux terminal
When the install runs
Then it asks for the disk or folder and the space the data server may use, stores both, and refuses a folder that is missing, not writable, on a disk that is not mounted, or on the disk that holds the keys

**AC-2: Isolation (S1-6, D10)**
Given an installed data server and the root steps of D10 done
When any account other than the data server's and the administrator's tries to read the master key, the private half of the key pair, the token, a secret or a database file, to connect to the database, or to reach any of them through a container engine it can use or through sudo
Then every attempt is refused; no working account is in the `docker` or `lxd` group, and the working account has no sudo

**AC-3: Keys arrive sealed, nobody copies them (E2, D9, D11)**
Given a join code from the admin page typed into setup
When the install is done
Then the join code is readable by the data server's account only and gone after its first use; the places for the key pair, the token, the keys and the secrets exist, owned by that account and readable by it only, the key pair's place not on the file disk; once enrolled (task AZ-4521), the install's key check shows the key matches the installation without printing it; no join code, token, key or secret passes through git, chat or a log, and no one copies one by hand

**AC-4: After a reboot**
Given a reboot of zxstation with nobody logged in
When it is up
Then the data server runs by itself; if the file disk is not mounted it writes nothing there or anywhere else and says why

**AC-5: Ready to serve**
Given an installed data server
When the completeness check runs
Then it lists every missing item among key, key check file, secrets, settings, a valid token, the newest bundle version and the release that matches the main server's, and passes only when none is missing

**AC-6: Private path**
Given the address setting pointing at a private path to the main server
When the data server connects
Then every connection uses that path, and without the setting it uses the main server's web address

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| - | none: installation scripts and host setup (owner's testing direction); the enrolment and bundle rules are tested in tasks AZ-4511 and AZ-4540 | - |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1 | real zxstation, manual, recorded once | answers and four refusals | as stated | R3 |
| AC-2 | manual, recorded once, from each non-administrator account, after the D10 root steps | every read path, the container engine, sudo, group membership | refused; groups and sudo as stated | S1-6 |
| AC-3 | manual, with a join code from rig's admin page, recorded with task AZ-4521's first enrolment | file owners and modes, join code removed, key check, search of logs and git | as stated, match, no leak | AC-43 |
| AC-4 | manual reboot, and one with the disk unmounted | start behaviour | as stated | |
| AC-5 | manual, one item removed | completeness list | item named | |
| AC-6 | manual, with and without the setting | where connections go | as stated | |

## Human and root steps

- Owner: says whether the 1.8 TB disk's contents are still needed; erasing it needs the owner's explicit word after they are seen (need N7).
- Owner: adds the data server on rig's admin page and types the join code into setup; nothing else is copied.
- Root on zxstation (owner), from D10:
  - prepare and mount the disk, with storage mounted before anything that writes to it starts;
  - create the data server's system account and its folders; enable start at boot without a login for it (for a rootless engine of that account, lingering);
  - install what a per-user rootless engine needs (`rootlesskit` and friends are not installed today, trial host facts);
  - create a separate administrator account that agents never use;
  - remove every working account from the `docker` and `lxd` groups; remove sudo from the working account;
  - move development to per-user rootless Docker, and the other projects' containers off the shared engine; protect the shared engine's data folders;
  - move rig deploy access (the login and rig's secret files now held by the working account) to the administrator account;
  - end every session started before these changes (log out or reboot), since an old session keeps the old rights.

## Constraints

- Nothing secret and no address in the repository.
- An install without a data server needs none of this and gains no new step (checked in task AZ-4521).
- Boot order matters on this host: storage must be mounted before anything that writes to it starts (gotcha `containerd-can-start-before-develop-is-mounted`).
- The restriction "Docker Compose is the install" is kept with a rootless engine of the data server's account (ADR-019 C5); native services are the fallback if that engine cannot run here.
- The check-in address of D14 stays in this machine's own secret file, never in the bundle.

## Insertion points (existing code)

`deploy/compose.yml`, `deploy/rig/rig-secrets.sh` (secret file names and modes), `_docs/02_document/deployment/environment_strategy.md` (master-key rule, changed by D11), `scripts/dev/docker-host-setup.sh` (development tooling on the shared engine today), `_docs/04_deploy/rig_runbook.md` (deploys from a zxstation checkout).

## Risks & Mitigation

**Risk 1: An account that is root in practice**
- *Risk*: membership in a shared container engine, lxd, or administrator rights defeats the separation (trial T1).
- *Mitigation*: the D10 root steps; AC-2 tries those paths; development tools and agents run as accounts that fail them.

**Risk 2: A release on zxstation older than rig's**
- *Risk*: it cannot serve the replicated database.
- *Mitigation*: AC-5, and task AZ-4520 raises it.

**Risk 3: Development breaks after leaving the shared engine**
- *Risk*: the project's test stacks and other projects may not run under a per-user rootless engine (D10, not verified).
- *Mitigation*: try them right after the root steps; report what fails before the data server is installed.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: master key and readable database on a development machine (D6) | Owner | accepted-risk | High |
| S1-6 holds only after the D10 root steps; they are not done yet | Owner | open | High |
| Contents of the 1.8 TB disk are unread (N7) | Owner | open | High |
| Whether the data server can restart itself under the D10 isolation (D11 "Not verified") | task AZ-4521 | open | Medium |
