# The data server pulls a verified copy of every stored file

**Task**: AZ-4513_copy_engine
**Name**: Copy engine of the data server
**Description**: The data server finds what it does not hold, pulls it, counts it only after verification, catches up after being off and stops when its space is full
**Complexity**: 5 points
**Dependencies**: AZ-4511_data_server_enrolment, AZ-4512_stored_file_check_and_install
**Component**: 21 data_server
**Tracker**: AZ-4513
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-2.

## Problem

Every file exists once, on rig. A copy is only worth something if it is complete, proven, resumable and does not harm the main server when the second machine is away.

## Outcome

- The data server converges to holding every stored file of the main server: user files, previews, transcodes and retained replaced or deleted files.
- Being off, interrupted or full never loses a held copy and never affects the main server.

## Scope

### Included
- Working out what is missing, pulling, verifying, bookkeeping of held files, retry and resume, space limit and free-space floor, bounded concurrency.

### Excluded
- Removing copies (06), repair (07), routes (08), asking for the limit at install (09), status and alarms (12), run loop wiring (13), copying only chosen folders (P2).

## Acceptance Criteria

**AC-1: Catch up after a day off (S1-2)**
Given a data server that was off while the main server took uploads, replacements and deletions
When it is on again
Then the main server worked as before in the meantime, and the data server transfers only files it does not hold; no held file is transferred again, also after a restart

**AC-2: Counted only after verification**
Given a transfer that is cut, or delivers wrong bytes
When the engine continues
Then the file is not counted, it is tried again, and it counts only once it passes 04's check and is durable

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

## Non-Functional Requirements

**Performance**
- Transfers use a configured number of lanes so that the first full copy does not crowd out users of the shared main host.

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | plan after a gap, and after a restart, against a real volume | only missing files requested |
| AC-2 | cut transfer, corrupt bytes | not counted, retried |
| AC-3 | each file kind and state | the expected set |
| AC-4 | limit and floor with short values | stops, drops nothing, resumes |
| AC-5 | unreachable and refused source | backoff, nothing removed, distinct report |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1 | covered by the pipeline component test (13) and the drill (17) | day-off catch-up | no re-transfer | S1-2 |

## Constraints

- New files must be able to meet the 15 minutes of S1-1 (checked in task AZ-4521): the interval is configuration with short test values.
- No timer-driven "anything new?" between a web or mobile client and the server is added; how the data server learns of new files follows the answers of task AZ-4509.
- The data server never writes to the replica database.

## Insertion points (existing code)

New component; consumes the stored-file operations of task AZ-4512; `src/components/04_blobstore/src/layout.rs` and `path.rs` fix the file layout it mirrors.

## Risks & Mitigation

**Risk 1: A file is collected on the main server while being copied**
- *Risk*: an endless retry.
- *Mitigation*: a file that no longer exists leaves the wanted list; removal rules are task AZ-4514's.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Free space needed on zxstation beyond today's data and growth is not estimated (need N7) | Owner | open | Medium |
