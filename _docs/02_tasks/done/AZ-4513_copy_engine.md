# A data server pulls a verified copy of every stored file

**Task**: AZ-4513_copy_engine
**Name**: Copy engine of the data server
**Description**: Each data server finds what it does not hold, pulls it by id in HTTPS byte ranges from the sources the wanted list names, counts it only after verification, waits for a missing key instead of calling the file damaged, catches up after being off and stops when its space is full
**Complexity**: 5 points
**Dependencies**: AZ-4511_data_server_enrolment, AZ-4512_stored_file_check_and_install
**Component**: 21 data_server
**Tracker**: AZ-4513
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-2.

## Problem

Every file exists once, on rig. A copy is only worth something if it is complete, proven, resumable and does not harm the main server when a data server is away. An installation may have zero, one or several data servers (ADR-019 D8); step 1 is tried with one (zxstation).

## Outcome

- Each data server converges to holding every stored file of the main server: user files, previews, transcodes and retained replaced or deleted files.
- Being off, interrupted, full or short of a key never loses a held copy and never affects the main server.
- Nothing assumes exactly one data server: each keeps its own bookkeeping, progress and state under its own id.

## Scope

### Included
- Working out what is missing; the wanted list, where each file names its sources (today the main server only); pulling by file id in HTTPS byte ranges, resuming from the last range received; verifying; bookkeeping of held files on the data server, keyed by data server and timed by its own clock (ADR-019); the "waiting for key" state (D11); retry and resume; space limit and free-space floor; bounded concurrency.
- Dialling the main server's web address, or the address setting when it points at a private path (D8).

### Excluded
- Removing copies (06), repair (07), routes (08), asking for the limit at install (09), key delivery (D11, task AZ-4540), status, alarms and the outside check-in (12), run loop wiring (13), copying only chosen folders (P2), other holders as sources and a swarm (later, `solution_draft02.md`).

## Acceptance Criteria

**AC-1: Catch up after a day off (S1-2)**
Given a data server that was off while the main server took uploads, replacements and deletions
When it is on again
Then the main server worked as before in the meantime, and the data server transfers only files it does not hold; no held file is transferred again, also after a restart

**AC-2: Counted only after verification**
Given a transfer that is cut, or delivers wrong bytes
When the engine continues
Then a cut transfer continues from the last range received, a file with wrong bytes is not counted and is fetched again, and a file counts only once it passes 04's check and is durable

**AC-3: Everything stored**
Given committed files, previews and transcodes, retained replaced files and an upload in progress
When the copy is complete
Then all but the upload in progress are held

**AC-4: Full**
Given a configured space limit or free-space floor that the next file would cross
When the engine reaches it
Then copying stops, "full" and the number of files waiting are reported, no held copy is dropped to make room, and copying resumes after the limit is raised

**AC-5: Refused or unreachable**
Given the main server is unreachable, or refuses the credential
When the engine runs
Then it waits and retries with growing pauses, keeps everything it holds, and reports which of the two it is

**AC-6: Waiting for key (D11, AC-80)**
Given a file whose record names a key id this data server does not hold yet (for example a new key the admin made current over the confirmation gate while the data server was off)
When the engine checks it
Then the file counts as "waiting for key" with a count that status can report, never as damaged or failed, is not fetched again in a loop, and is checked and counted as soon as the key arrives

**AC-7: Sources come from the wanted list**
Given a wanted list that names one or more sources for each file
When the engine pulls
Then it asks only listed sources, by file id and byte range, tries the next listed source when one fails, and no step relies on the source being the main server

**AC-8: Several data servers**
Given two data servers enrolled with the same main server
When both copy
Then each keeps its own bookkeeping, progress and full or waiting state under its own id, and one being off, full or revoked changes nothing for the other

## Non-Functional Requirements

**Performance**
- Transfers use a configured number of lanes so that the first full copy does not crowd out users of the shared main host.
- Pieces stay within the body limit of the public proxy path (task AZ-4516 AC-3).

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | plan after a gap, and after a restart, against a real volume | only missing files requested |
| AC-2 | cut transfer, corrupt bytes | resumes from the last range; corrupt not counted, fetched again |
| AC-3 | each file kind and state | the expected set |
| AC-4 | limit and floor with short values | stops, drops nothing, resumes |
| AC-5 | unreachable and refused source | backoff, nothing removed, distinct report |
| AC-6 | file under a key id missing from the ring, then the key added | waiting for key, no finding, no refetch loop; counted after the key |
| AC-7 | wanted list with two fake sources, the first failing | second source used; no unlisted source called |
| AC-8 | two engines against one fake main server, one stopped or full | the other unaffected; separate bookkeeping |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1 | covered by the pipeline component test (13) and the drill (17) | day-off catch-up | no re-transfer | S1-2 |

## Constraints

- New files must be able to meet the 15 minutes of S1-1 (checked in task AZ-4521): the interval is configuration with short test values.
- No timer-driven "anything new?" between a web or mobile client and the server is added. The data server dials the main server over the built-in link (D8); the AZ-4509 decisions do not say how it learns of new files, see Flagged concerns.
- The data server never writes to the replica database.
- Stored bytes cross a CDN proxy that ends TLS on the public path (trial T4); they are encrypted as stored and carry ids only.

## Insertion points (existing code)

New component; consumes the stored-file operations of task AZ-4512; `src/components/04_blobstore/src/layout.rs` and `path.rs` fix the file layout it mirrors.

## Risks & Mitigation

**Risk 1: A file is collected on the main server while being copied**
- *Risk*: an endless retry.
- *Mitigation*: a file that no longer exists leaves the wanted list; removal rules are task AZ-4514's.

**Risk 2: The public proxy is slow or limits bulk transfer**
- *Risk*: the first full copy takes too long, or the proxy's terms stop it.
- *Mitigation*: the speed through the proxy is measured in task AZ-4518; the address setting can point the data server at a private path (D8).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Free space needed on zxstation beyond today's data and growth is not estimated (need N7) | Owner | open | Medium |
| The CDN proxy's terms may limit bulk file transfer on free plans (interpretation not verified, `solution_draft02.md`) | Owner | open | Medium |
| How a data server learns of new files (its replica, an interval, or a notice over the link) is not settled by D8 or named in task AZ-4510 or AZ-4516 | Parent | settled 2026-12-06 by D22: `copy_step` runs on a configured interval of the run loop (AZ-4521); the held set is the volume itself (04's `stored_len`), cut transfers keep their ranges in a staging folder, "waiting for key" comes from the wanted list's key id | Low |

## Precise behaviour (implementation, batch 166)

Code: `src/components/21_data_server/src/copy/`. Contract detail: `_docs/02_document/contracts/21_data_server/ports.md` § Copy (AZ-4513).

- **Wanted list** (`MainCopySource::wanted`): `blobs` rows `committed`, or `gc_pending` for a `replaced` or `deleted` file (kept for the retention time), with a size, in id order, only for an enrolled data server (others get an empty last page). An upload in progress and a blob collected at once (`account_deleted`, `derived_removed`) are not listed. `stored_len` is the main server's file length from 04; the main server is the only holder, and is left out while its own file is marked unavailable or absent (nothing could be fetched from it).
- **Hand-out** (`open_stored`): enrolled data server, wanted file, not marked unavailable; else `NotAvailable`. Bytes exactly as stored, whole or by inclusive range.
- **Held** = 04's `stored_len` finds the file on the data server's volume. Held files are never fetched again, also after a restart (AC-1).
- **Waiting for key** = 04's `check_held` on the replica's record answers `KeyNotHeld` (it looks the key id up before reading any file). Counted in `waiting_for_key`, never fetched, never `rejected`; fetched in the first step after the key is loaded (AC-6).
- **Record**: read from the data server's read-only replica in one system-scope statement; a file whose record has not arrived yet is skipped in that step.
- **Transfer**: byte ranges of `range_size` (default 16 MiB, at most 64 MiB) from the listed holders in order; each range written and synced to `<staging root>/<data server id>/<blob id>.part` before the next; a cut keeps what arrived and the next holder, or the next step, continues from that byte (AC-2, AC-7). The full file goes to 04's `offer`: `Installed`/`KeptHeld` = `verified`; `Rejected` = `rejected`, staged bytes dropped, fetched again from the start in the next pass.
- **Space** (AC-4): before each file, held bytes + planned bytes must stay within `space_limit`, and free bytes must stay at least `free_floor` + twice the planned bytes; otherwise `stopped_full`, and the step's remaining files to fetch count in `CopyStepSummary::waiting_for_space` (the contract field); the next step starts at the first file left waiting. Nothing held is removed.
- **Outages** (AC-5): `MainUnreachable` or `Revoked` (credential refused), then no call until a pause of 30 s doubling to 30 min (settings) has passed.
- **Steps**: one at a time per engine; up to `limit` files to fetch, from the position the last step reached (in memory), wrapping at the end of the list. `lanes` (default 2) files move at once.

- **Volume usage**: 04's `StoredBlobs::volume_usage` gives `VolumeUsage { held_bytes, free_bytes }` (installed blob files only; free bytes as the writer's floor check sees them). The engine reads it through 21's `SpaceGauge` trait; the production gauge is `StoredSpace(Arc<dyn StoredBlobs>)`, which AZ-4521 wires in. Tests use a gauge with a settable free figure.
- **Result**: `copy_step` returns `CopyStepSummary` directly, including `waiting_for_space`.
