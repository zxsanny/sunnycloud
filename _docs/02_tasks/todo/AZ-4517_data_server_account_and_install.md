# Install the data server on zxstation under its own account

**Task**: AZ-4517_data_server_account_and_install
**Name**: Data server installation and isolation
**Description**: A Linux terminal install that asks for the disk and the space, runs the data server where no other account can read its key and database, and puts there everything needed to serve the site
**Complexity**: 5 points
**Dependencies**: AZ-4509_takeover_design_decisions
**Component**: deploy (data server)
**Tracker**: AZ-4517
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-6; requirements E2 (zxstation holds the master key and what it needs to serve), R3 (the installer asks which disk or folder and how much space; Linux terminal) and R4 (zxstation's 1.8 TB disk is used).

## Problem

zxstation is a development machine where several accounts and tools work. It is to hold the master key and a readable database.

## Outcome

- The data server has its own account, storage and start at boot.
- No account but its own and the administrator's can read the key or the database.
- A takeover would find the key, secrets, settings and the matching release already there.

## Scope

### Included
- Install and uninstall instructions and script, the two questions (disk or folder, space), isolation as answered for OP-3, placing key and secrets as answered for OP-4, a check that lists anything missing for a takeover, start at boot without a login.

### Excluded
- Database replication (10), the switch (14), Windows and macOS installers, preparing or erasing a disk without the owner's word.

## Acceptance Criteria

**AC-1: The two questions (R3, R4)**
Given a Linux terminal
When the install runs
Then it asks for the disk or folder and the space the data server may use, stores both, and refuses a folder that is missing, not writable, on a disk that is not mounted, or on the disk that holds the key

**AC-2: Isolation (S1-6)**
Given an installed data server
When any account other than the data server's and the administrator's tries to read the master key, a secret or a database file, to connect to the database, or to reach any of them through a container engine it can use
Then every attempt is refused

**AC-3: Key placed and proven (E2)**
Given the master key and secrets placed as OP-4 says
When the install checks them
Then the key is shown to match the installation without being printed, and no key or secret passes through git, chat or a log

**AC-4: After a reboot**
Given a reboot of zxstation with nobody logged in
When it is up
Then the data server runs by itself; if the file disk is not mounted it writes nothing there or anywhere else and says why

**AC-5: Ready to serve**
Given an installed data server
When the completeness check runs
Then it lists every missing item among key, secrets, settings and the release that matches the main server's, and passes only when none is missing

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| - | none: installation scripts and host setup (owner's testing direction) | - |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1 | real zxstation, manual, recorded once | answers and four refusals | as stated | R3 |
| AC-2 | manual, recorded once, from each non-administrator account | every read path | refused | S1-6 |
| AC-3 | manual | key check, search of logs and git | match, no leak | AC-43 |
| AC-4 | manual reboot, and one with the disk unmounted | start behaviour | as stated | |
| AC-5 | manual, one item removed | completeness list | item named | |

## Human and root steps

- Owner: says whether the 1.8 TB disk's contents are still needed; erasing it needs the owner's explicit word after they are seen (need N7).
- Root on zxstation: prepare and mount the disk, create the account, set up whatever OP-3 chose, take development accounts away from anything that gives them this access.
- Owner: provides the master key and secrets as OP-4 says, never pasted in chat.

## Constraints

- Nothing secret and no address in the repository.
- An install without a data server needs none of this and gains no new step (checked in task AZ-4521).
- Boot order matters on this host: storage must be mounted before anything that writes to it starts (gotcha `containerd-can-start-before-develop-is-mounted`).

## Insertion points (existing code)

`deploy/compose.yml`, `deploy/rig/rig-secrets.sh` (secret file names and modes), `_docs/02_document/deployment/environment_strategy.md` (master-key rule).

## Risks & Mitigation

**Risk 1: An account that is root in practice**
- *Risk*: membership in a shared container engine or password-less administrator rights defeats the separation.
- *Mitigation*: AC-2 tries those paths; development tools and agents must run as accounts that fail them.

**Risk 2: A release on zxstation older than rig's**
- *Risk*: it cannot serve the replicated database.
- *Mitigation*: AC-5, and task AZ-4520 raises it.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: master key and readable database on a development machine (D6) | Owner | accepted-risk | High |
| Development accounts on zxstation use the shared container engine, so S1-6 cannot hold on today's setup (ADR-019 OP-3); task AZ-4509 must close this | Owner | open | High |
| Contents of the 1.8 TB disk are unread (N7) | Owner | open | High |
