# The database follows on each data server within seconds

**Task**: AZ-4518_database_replication_and_lag_alarm
**Name**: Continuous database copy and its lag alarm
**Description**: The main server's database is replicated continuously to each data server inside one authenticated WebSocket that the data server opens to the main server's API, kept readable there, bounded for an absent server, and an alarm fires when it falls behind; the link is measured once between the real hosts through the public proxy
**Complexity**: 5 points
**Dependencies**: AZ-4509_takeover_design_decisions, AZ-4510_data_server_contracts, AZ-4511_data_server_enrolment, AZ-4516_data_server_routes, AZ-4517_data_server_account_and_install
**Component**: deploy (replication settings on both roles) and 21 data_server (the data server's end of the tunnel, rebuild, lag)
**Tracker**: AZ-4518
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-9; requirements D7 (a loss of only seconds) and E3 (proposed: the copy travels encrypted and is readable on zxstation by the data server only); the cross-host part of the link trial moved here from task AZ-4509 (trial T3 note).

## Problem

Losing rig today loses the index of every file and the keys that open them. The owner accepts a loss of seconds, not of hours. rig's database is reachable inside its own Compose network only, and a data server may sit on a network rig cannot reach (ADR-019 D8). An installation may have zero, one or several data servers.

## Outcome

- A readable copy of the database on each data server follows rig within seconds.
- Falling behind is noticed and reaches the owner, and an absent data server cannot harm rig.
- Adding a data server needs no networking work and no root on rig; revoking one ends its replication.

## Scope

### Included
- **Replication setup, main server role**: PostgreSQL's own asynchronous streaming replication from the main database; the rule that lets replication connections come only through the API's tunnel; the value of `max_slot_wal_keep_size`, set before the first slot is created (today it is unbounded on rig).
- **Replication setup, data server role**: the standby, which takes its first base copy, and every rebuild, with a fast checkpoint; the data server's end of the tunnel, which listens locally for the standby and opens one WebSocket per connection to the main server's web address, or the address setting when it points at a private path (D8); automatic rebuild from a fresh base copy after the cap is exceeded.
- **The tunnel route on the main server**: an authenticated WebSocket route on the API's public listener that admits only an enrolled, non-revoked data server's token and forwards bytes only to the API's own database; closed within 5 s on revoke. Trial T3's prototype shows the shape (about 40 lines on axum's WebSocket).
- **The replication port** of task AZ-4510: creating (without a usable password) and removing each data server's replication login and slot when task AZ-4511 asks (at enrolment and revoke), and `set_verifier`, which re-passwords an existing login only (an absent login is `LoginAbsent`, never created) when AZ-4540 applies a confirmed bundle's password (D21, owner 2026-12-06: "Apply on confirm"). The password is made by AZ-4540 and travels only in the sealed bundle (D11); the main server holds only its SCRAM verifier while it waits for the confirmation, never the password, and never in a log.
- **Who creates the logins (D16, owner 2026-12-05: "New narrow role")**: a NOLOGIN role `sunnycloud_replication_admin` with only `CREATEROLE REPLICATION` owns SECURITY DEFINER functions (fixed `search_path`, `REVOKE ... FROM PUBLIC`, `GRANT EXECUTE` to `sunnycloud`, the `audit_log_purge` pattern): create one login (no usable password) and its slot, re-password an existing login from a verifier (refuses an absent one), remove one, and a sweep of prefixed logins and slots with no enrolled row (at API start and after each revoke). Each function builds the login and slot names from the data server id itself and takes the password only as a SCRAM verifier made in Rust; it refuses while `max_slot_wal_keep_size` is unbounded. The role is created by `10-roles.sh` on an empty volume and by an automatic one-shot step (database superuser password) before `migrate` on existing volumes; the API's start check also refuses an API role with `CREATEROLE` or `REPLICATION` (`src/shared/db/src/roles.rs`). The PostgreSQL 16+ rules this relies on (a CREATEROLE role alters or drops only roles it has ADMIN OPTION on) are proven by the first test against the real roles. A deploy change on rig needs the owner's OK when it is rolled out.
- **PostgreSQL's own TLS inside the tunnel**: the main database's replication connections require TLS; the data server checks the database's certificate against the fingerprint delivered in the sealed bundle. A certificate renewal has the same ordering problem as the password (D21): the bundle carries both the old and the new fingerprint while a renewal is under way, and the main server switches certificates only after every enrolled data server confirmed a bundle with the new one. The CDN proxy in front of the public name ends HTTPS (trial T4), so without this the replication stream (names, accounts, wrapped keys) would be readable to that service.
- **Lag**: how far behind each copy is, measured from log positions and the data server's own clock; the alarm state per data server.
- **Real-host checks**: the measurements of AC-10, and AC-9 end to end, recorded once.

### Excluded
- The decision when to create or remove a replication login (task AZ-4511), the address setting question at install (task AZ-4517), dated database copies (11), status surface and delivery of alarms through the outside check-in of D14 (12), file routes and file transfer (05, 08), promoting the copy (14), replication back to rig (16), key delivery (D11).

## Acceptance Criteria

**AC-1: Seconds behind (S1-9)**
Given a data server up and linked through the tunnel, idle and during a burst of writes
When the delay is measured
Then the copy is at most 5 seconds behind at p95

**AC-2: Alarm (S1-9)**
Given a copy more than a minute behind, because it is slow, the tunnel is down or the main server cannot be reached
When the delay is evaluated from log positions and the data server's own clock
Then an alarm state is set for that data server with the time of the last confirmed change, it is one of the codes the outside check-in of D14 carries (task AZ-4520), and it clears when caught up; an idle main server with a healthy tunnel never raises it, and a clock difference between the machines never does

**AC-3: Travel and readers (E3)**
Given the tunnel and the copy
When inspected
Then the tunnel was opened by the data server to the main server's web address (or the address setting) over HTTPS, replication reaches the main database by no other way, the replication login still needs its own password, the replication stream inside the tunnel is PostgreSQL TLS checked against the pinned fingerprint (a stream without it is refused), and the copy is readable only by the data server's account

**AC-4: Data server away**
Given a data server off for a day or longer
When rig keeps working
Then rig behaves as before, the history rig keeps for that data server's slot stays under `max_slot_wal_keep_size`, and a data server that fell past the cap rebuilds itself from a fresh base copy on return and says so

**AC-5: Interruptions**
Given a redeploy of rig that restarts the database or the API, a restart of the data server, a dropped network, or the proxy cutting a long-lived connection
When it is over
Then replication resumes by itself from where the standby was

**AC-6: Read only**
Given the copy on a data server before any takeover
When a write is attempted
Then it is refused

**AC-7: Cap before slots, none without a data server**
Given an installation with zero, one or two enrolled data servers
When the main database is set up
Then the cap is bounded before any slot exists; with no data server no replication connection is accepted and no slot exists (AC-22); each enrolled data server streams through its own login and slot (created by task AZ-4511), and one rebuilding or absent does not touch another

**AC-8: Quick first copy**
Given a data server's first base copy or a rebuild
When it starts
Then it requests a fast checkpoint, so it does not wait on the main server's checkpoint pace (trial T3, 203 MB: 8.8 s with a fast checkpoint, 99 s and 187 s with the default spread checkpoint)

**AC-9: Revocation ends replication (D9), on the real hosts**
Given a data server replicating through the tunnel
When the admin revokes it
Then within 5 seconds (AC-21) its tunnel is closed and replication stops, and rig keeps no further history for it; the decision is task AZ-4511, the tunnel and the login removal are this task; this checks them end to end

**AC-10: Across the public path (moved from AZ-4509)**
Given rig and zxstation linked through the public proxy (a CDN proxy that ends TLS, then rig's own proxy; trial T4)
When measured once and recorded with this task's implementation report
Then the record holds the replication delay idle and under a burst of writes, the file transfer speed from rig to zxstation over the data server file route, and what the proxy does to a long-lived connection (idle cut-off, reconnects seen); a delay over AC-1 or a proxy that breaks the tunnel is a finding, with the address setting to a private path as the documented way round (D8)

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-2 | lag evaluation with the injectable clock: idle source, slow copy, no contact, recovery, clocks that differ | alarm only when more than the threshold behind |
| AC-4 | rebuild decision: slot gone or history past the cap, against a fake replication port | rebuild requested and reported; a healthy standby is never rebuilt |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-10 | both real hosts through the public proxy, manual measurement, recorded | p95 delay idle and under writes; file speed; long-lived connection | at most 5 s; figures recorded | S1-9 |
| AC-3 | manual | tunnel direction, no other way to the database, file permissions | as stated | |
| AC-4 | manual, with a small cap | rig disk use and rebuild | bounded, rebuilt | |
| AC-5 | manual: redeploy, restart | resume | resumes | |
| AC-6 | manual write attempt | refused | | |
| AC-7 | manual, install without a data server | no replication connection, no slot | none | AC-22 |
| AC-8 | manual, first copy | fast checkpoint seen on the main side | requested | |
| AC-9 | manual, revoke on the admin page | tunnel closed, replication stopped | within 5 s | AC-21 |

## Human and root steps

- No root on rig for the link: the API carries it (D8, trial T3). The cap and the replication connection rule are sunnycloud's own database settings, applied by its deploy.
- A rig deploy that changes the database's settings restarts it: announce it.
- The isolation of the data server's account on zxstation (D10) is root work in task AZ-4517; live data is replicated only after it (S1-6).
- The owner points the address setting at a private path if AC-10 shows the public proxy is too slow or breaks the tunnel.

## Constraints

- PostgreSQL's own replication, asynchronous (a synchronous standby can hang writes); the same major version on both sides.
- The API's end of the tunnel keeps no state; the standby resumes from its own position (trial T3).
- A replication login is not an application role and reaches the database only through the API's tunnel (ADR-014 as amended by ADR-019).
- An install without a data server enables none of this (checked in task AZ-4521).
- Thresholds, the cap and the address setting are configuration.
- No new infrastructure test suite (owner's testing direction).

## Insertion points (existing code)

`deploy/compose.yml` (db service), `deploy/rig/compose.rig.yml`, `deploy/rig/rig-deploy.sh`, `deploy/postgres/initdb.d/10-roles.sh` (roles are created on an empty volume only), `src/shared/db/` (role checks at connect).

## Risks & Mitigation

**Risk 1: An absent copy fills the shared host's disk**
- *Risk*: rig keeps change history without end (`max_slot_wal_keep_size` is unbounded on rig today).
- *Mitigation*: AC-4 and AC-7: cap set before the first slot; rebuild past it.

**Risk 2: A migration on rig meets an older release on zxstation**
- *Risk*: the copy has a schema the standing release cannot serve.
- *Mitigation*: task AZ-4517 AC-5 and task AZ-4520 report the mismatch.

**Risk 3: The proxy cuts or slows long-lived connections**
- *Risk*: replication stalls or keeps reconnecting.
- *Mitigation*: resume is automatic (AC-5); AC-10 measures it; the address setting to a private path (D8).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: a route towards database replication on a public address and one replication login per data server (D8; ADR-019 amends ADR-014) | Security audit | open | High |
| revisit-security: the data server drops and recreates its own replication slot over the replication protocol when it rebuilds (D26); any replication login can drop any slot, so a compromised data server could drop another's | Security audit | open | Medium |
| E3 "travels encrypted": the CDN proxy ends TLS (T4) and rig's database has `ssl=off`; settled in AZ-4509 (2026-12-05) by PostgreSQL TLS inside the tunnel with the certificate fingerprint in the sealed bundle (AC-3). The tokens and the file list still cross the proxy as user sessions do today | Parent, AZ-4509 | settled | High |
| E3 is proposed, not confirmed | Owner | open | Low |
| A replica repeats a wrong deletion within seconds (ADR-019 C3) | settled by D12, task AZ-4519 | closed | High |
| New dependencies on AZ-4511 (logins, slots, revoke) and AZ-4516 (file route for AC-10); the tunnel route itself is this task (Scope). The dependencies table lists both | Parent | settled | Low |
| Which database role creates and removes replication logins and slots (ADR-014 gives the API role DML only) | Owner, D16 | settled 2026-12-05: a new narrow role owns SECURITY DEFINER functions (Scope) | High |

## Notes from the cumulative review of batches 164-166 (2026-12-06)

- **Certificate rotation needs two fingerprints in one bundle** (review finding 8). Bundle extra format 1 (`21_data_server/src/extra.rs`) carries at most one database certificate fingerprint, set once in the `MainKeyDelivery` constructor. While the database certificate changes, a data server has to accept both the old and the new certificate. This task therefore: adds extra format 2 with a list of fingerprints (the reader keeps accepting format 1); reads the fingerprints from a provider port when each bundle is sealed, not from a constructor value; and records per bundle version which fingerprints were delivered, so the old certificate is retired only after every enrolled data server confirmed a version that carries the new one.
- **The removal keeper needs the lag** (batch 167, AZ-4514): implement 21's `ReplicaLag::behind()`; an unknown lag must answer `true`, which holds removals.
