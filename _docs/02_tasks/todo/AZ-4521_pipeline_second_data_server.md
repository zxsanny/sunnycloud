# Pipeline: from a commit on the main server to a verified copy on each data server

**Task**: AZ-4521_pipeline_second_data_server
**Name**: Data server pipeline and wiring
**Description**: Wire enrolment, key delivery, copy, removal delay, repair, status and check-in into the two roles of the server so they run against the real components for zero or more data servers, and keep a single-machine installation exactly as it is
**Complexity**: 5 points
**Dependencies**: AZ-4511_data_server_enrolment, AZ-4540_key_delivery_and_rotation_gate, AZ-4512_stored_file_check_and_install, AZ-4513_copy_engine, AZ-4514_removal_delay_and_mass_delete_stop, AZ-4515_damaged_file_repair, AZ-4516_data_server_routes, AZ-4517_data_server_account_and_install, AZ-4518_database_replication_and_lag_alarm, AZ-4519_dated_database_copies, AZ-4520_copy_status_and_alarms, AZ-4530_data_server_admin_page
**Component**: 12 operator_cli (composition root)
**Tracker**: AZ-4521
**Epic**: AZ-4508 (E-33)

**Owns**: checks S1-1 and S1-7.

## Problem

Each part works alone. Nothing yet runs the data server role, enrols it with the main server, delivers its keys, or offers the admin its actions, and the new parts must not reach installations that have one machine.

## Outcome

- A data server runs from the same release in its own role, enrols itself with a join code, receives its keys sealed to it and keeps copying without being asked.
- The admin adds, lists, rotates and revokes data servers on the admin page (D9), and reads status (AZ-4520) on the Health tab of the admin page and through operator commands; a mass-delete freeze shows there as an alarm. Releasing a freeze or keeping its files is an operator command only in the copy slice: no route or admin-page action exists for it.
- Any number of data servers works the same way, one or many; installations without a data server are unchanged.

## Scope

### Included
- Composition of both roles, the run loop of the data server, its first-start enrolment with a join code (D9) and key delivery on every connect (D11), wiring the admin page's data server actions to 21, the operator commands (status, release a freeze, keep its files: command line only in this slice), the janitors (self-check, removals, dated database copies), the check-in sender (D14), typed configuration, install and operations documentation for the step.

### Excluded
- Business rules (03 to 07, 11, 12), replication setup (10), takeover and return (14, 16), building the admin page itself (task AZ-4530), the root work on zxstation (D10, the owner's).

## Acceptance Criteria

**AC-1: New file arrives (S1-1)**
Given the main server and zxstation up, zxstation after the account changes of D10 with the data server installed under its own account (AZ-4517), and the link idle
When a file is added on the main server
Then it appears on zxstation, verified and counted, within 15 minutes

**AC-2: One machine is unchanged (S1-7, AC-22)**
Given an installation with no data server
When it is installed from the guide or upgraded
Then it needs no new step, setting, service, port or database login, runs no data server work, raises no new alarm, and keeps all data

**AC-3: Driven in production**
Given the two roles as released
When each is started
Then enrolment, key delivery, copy, removal delay, repair, self-check, dated database copies, status and check-in are each driven by a production entry point against the real components, with no stand-in

**AC-4: Automatic enrolment and keys (D9, D11)**
Given the admin added a data server on the admin page and a fresh data server install given its one-time join code
When the data server starts
Then it exchanges the code over the link for its own token, makes its own key pair, receives the key ring, the key check file and the takeover secrets sealed to that key pair, and starts copying; no command runs on the main server and no file is carried by hand; a used or expired code is refused

**AC-5: Keys follow rotation (D11)**
Given an enrolled data server and a new master key added on the main server
When the data server next connects
Then it receives the new sealed bundle version and confirms it, and the new key becomes current only after every enrolled data server has confirmed it, unless the admin overrides with a warning

**AC-6: End to end**
Given a main server and a data server with their own file folders on a real database
When a file is committed, then damaged on the main side
Then it is copied and verified, status shows nothing missing, and it is repaired

**AC-7: More than one**
Given two data servers enrolled against one main server
When a file is committed and one of them is then revoked on the admin page
Then each copies and verifies it on its own with its own figures, and only the revoked one is refused from then on, with its replication cut

**AC-8: Restarts**
Given either side restarted in the middle of a copy
When both are up again
Then the file ends up held exactly once and the figures are right

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-2 | start with no data server settings: services, janitors, health items, check-in | same lists as before, nothing sent |
| AC-3 | composition lists per role | every part registered |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-4, AC-6, AC-7, AC-8 | one component test in the server crate, real database, one main and two data server folders | join, commit, copy, damage, repair, revoke one, restart | as stated | S1-1, S1-3 |
| AC-1, AC-4, AC-5 | real hosts, manual, recorded once, after D10's changes on zxstation | join with a code, time from commit to verified copy, one key rotation | at most 15 min; no hand step | S1-1 |
| AC-2 | review of the release files and a start without a data server | no difference in required steps | unchanged | AC-22 |

## Human and root steps

- The owner's root work on zxstation from D10 is done before the real-host checks: a separate administrator account that agents never use; the working accounts leave the shared Docker engine and lxd; the working account loses sudo; development moves to per-user Docker; rig deploys move to the administrator.
- The admin adds the data server on the admin page and gives its join code to the install; nothing else is carried by hand.
- The owner creates the outside checks and puts each machine's check-in address in that machine's own secret file (D14), if wanted.

## Constraints

- No SQL, file work or business rule in 12; one business call per command or admin action.
- Every data server is keyed by its id; nothing assumes exactly one.
- No new container or network test suite (owner's testing direction); the end-to-end check is one component test.
- Defaults for the interval must leave room inside the 15 minutes.
- The data server reaches the main server at its own web address; an address setting may point it at a private path (D8).

## Insertion points (existing code)

`src/server/src/root/` (builders and late lists), `src/server/src/commands/`, `dispatch.rs`, `serve/start.rs`, `janitor/`, `src/server/tests/pipeline_*.rs` (pattern), `src/server/src/key_commands.rs` (rotation), `_docs/02_document/deployment/deployment_procedures.md`, `_docs/04_deploy/rig_runbook.md`.

From AZ-4538: a data server's keyring is `MasterKeyring::with_key_folder` (no key folder setting exists yet: this task adds it to the typed configuration); its key pair comes from `KeyringTransfer::new_recipient` (D19, made at `join`, AZ-4511); `KeyDoctorCheck` still reads only the configured key files and needs the key folder on a data server. From AZ-4540: the main server's start calls 21's rotation-gate check with the loaded current key id, and this task adds the operator command for `override_gate`; the run loop's `refresh_keys` fetches the bundle, hands it to 21's receiver and sends the confirmation. Decisions D20 ("Reload in place") and D21 ("Apply on confirm"), 2026-12-06: a data server's start first confirms a replication password left pending by an earlier run, then fetches its bundle before anything needs keys (a fresh server has no key check until its first bundle; with the main server unreachable, `FileMissing` at start means "retry", not damage); installed keys are loaded at once, so no restart follows a rotation; the replication connection switches to the bundle's password only when the confirmation answers "live", and a reconnect after a lost "live" reply re-confirms first. The re-confirm at start sends the ids the running keyring loaded (`load_and_verify`), since the receiver holds none; `KeyBundleReceiver::pending_version()` names the version, and `confirmed(version, answer)` promotes the password. From AZ-4511 (batch 165): wiring `MainEnrolment::new(db, audit, clock, EnrolmentPorts { transfer, replication, epoch, metrics, join_code_ttl })` and `MainAuthenticator::new(db, clock, epoch)`; the join code lifetime becomes a typed setting (default 15 minutes, `DEFAULT_JOIN_CODE_TTL`); the data server's join is `DataServerCredentials::make_key_pair`, the link call, then `keep_enrolment`. A rotated token can be minted again by a concurrent request, so the run loop keeps the previous token until a request with the new one is accepted and falls back to it on a refusal (the previous token works until the new one is first used).

## Risks & Mitigation

**Risk 1: A part built and never called**
- *Risk*: tests pass while nothing runs.
- *Mitigation*: AC-3, AC-6 and AC-7.

**Risk 2: The real-host check waits on root work**
- *Risk*: AC-1 cannot run on zxstation until D10's changes are made.
- *Mitigation*: the component test covers the logic; AC-1 is recorded NOT-RUN with the reason until then.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The pipeline step of decompose asks for an integration test; the owner wants no integration-layer suites. One component test is specified | Owner | open | Low |
| The feature adds a component, a stored record and a long-running role (complexity budget) | Owner | accepted with ADR-019 | Medium |
| revisit-security: a public route that takes join codes without sign-in (D9), a route towards database replication (D8), outbound check-in calls (D14) | Owner | accepted with ADR-019 | High |
| D10's root work on zxstation is not done yet; isolation (S1-6) is unmet until then | Owner | open | High |

## Notes from the cumulative review of batches 164-166 (2026-12-06)

The fixes for that review changed what this task wires (`ports.md` 1.2.0):

- `MainKeyDelivery::new(db, audit, clock, transfer, replication, epoch, db_cert_fingerprint)` takes 05's `PgEpochAdmin` as `epoch`: the rotation gate leaves out data servers enrolled before a restore.
- `KeyBundleReceiver::new(id, secret, transfer, &state_root)` keeps its files in `<state_root>/<data_server_id>/`. The replication connection reads the password and the fingerprint from `state_folder()`.
- `CopySettings::scan_budget` (default 10,000 listed files per step) goes into the typed configuration with the other copy settings.
- Token rotation in the run loop: a rotated token from a response (AZ-4516's header) is stored with `DataServerCredentials::keep_rotated`. `enrolment()` returns the tokens to offer, the current one first. After a request with the current token is accepted, the loop calls `rotation_accepted`. The link retries once with the previous token on 401 or 403 before it reports `Refused`.

Batch 167 (AZ-4514) adds to the wiring (`ports.md` 1.3.0):

- `CopyEngine::new` takes a `book_root`; `RemovalKeeper::new(id, book_root, RemovalPorts, RemovalSettings)` must get the same one (the owners files the copy engine writes, `<book root>/<id>/owners/`). It refuses a delay under 7 days with `RemovalSettingsError` at start.
- `removal_step` runs well inside every 15 minutes (AC-27) and never at the same time as a copy step.
- After a join: `clear_old_enrolments(new_id, &[state root, staging root, book root])`.
- The operator commands call `RemovalKeeper::release()` and `keep_files()`.
- `MainClockSkew` is implemented from the main server's time as the link last saw it; `None` (unknown) holds removals.

Batch 168 (AZ-4515) adds: `MainRepairIntake::new(db, the main server's stored-form port with unavailable marks, audit)`; `CopyEngine::repair_step` and `self_check_step` into `DataServerRun` (they share the copy step's pause, never run at the same time as another step); `CopySettings::check_budget` (default 512 MiB per step) in the configuration, with self-check steps spaced to read at about 04's `scrub_max_rate`.

Batch 169 (AZ-4516) adds to the wiring (`ports.md` 1.5.0):

- Call `HttpServer::with_data_servers(DataServerServices { … })` with the real ports. Without it every data server route, the join route and the admin data server routes answer the same 403 and call nothing.
- `MainRepairIntake::new` takes its own owner-only staging root (apart from every blob volume). An enrolled data server can stage up to the length it claims for an eligible file there before 04 checks it, so give the root a size limit (or a free-space check) and sweep stale `<data server id>/<blob id>.part` files.
- The web OpenAPI snapshot and client are regenerated whenever 11's document changes (`openapi_diff print`, `bun run gen:api`); the web CI job fails on drift.

## Notes from the cumulative review of batches 167-170 (2026-12-07)

- **The main server always wires `DataServerServices`**, with or without data server settings: the admin Data servers tab (AZ-4530) and the join exchange must work before the first data server exists, so an installation with no data server shows the tab's empty state, not a 403 error. Only the data server role is optional. This is inside AC-2: no new setting and no new required step; the routes simply stop refusing. Until this task lands, every admin who opens the tab sees "The data servers could not be loaded".
- **Why the removal step never runs beside a copy step:** `erase_account` reads an account's owners file and later removes it. A copy of that account that started before the account went `deleting` could append its owners line between the read and the removal and lose it. The copy would then wait the full removal delay instead of the 15 minutes of AZ-4514 AC-6. Keeping the two steps apart (above) closes that race. If they ever overlap, re-read the owners file just before removing it.
- **The mass-delete window and the scan pace:** a removed file's `first_seen` is set when the paced removal scan reaches it, not when the main server deleted it. If one full pass over the volume takes longer than the 24-hour window, 200 deletions made together can be spread over more than 24 hours and never trip the stop (AZ-4514 AC-3). Configure the removal cadence and `scan_budget` so that one full pass over the real volume (N7) takes well under 24 hours, and check it in the timing run of AC-4.

## Note from AZ-4564 (2026-12-07)

A data server's volume collects the same staging files a killed process leaves (`<id>.stage-<16 hex>`, `04_blobstore/src/stored/stage.rs`). On the main server 04's `OrphanSweeper` now removes those older than `orphan_sweep_age` (scan `Name::Staged`). The data-server role's wiring here must run the same stale-stage sweep on its volume (the sweeper's stage half needs no `blobs` rows), or the space a cut copy staged stays used.
