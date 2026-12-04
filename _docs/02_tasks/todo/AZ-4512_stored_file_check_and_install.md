# Hand out, check and install a stored file in its encrypted form

**Task**: AZ-4512_stored_file_check_and_install
**Name**: Stored-form file operations
**Description**: The blob store hands out a file exactly as stored, checks a received one against the file's record, and installs it without ever damaging a good copy
**Complexity**: 3 points
**Dependencies**: AZ-4510_data_server_contracts
**Component**: 04 blobstore
**Tracker**: AZ-4512
**Epic**: AZ-4508 (E-33)

**Owns**: requirement E1 for stored files (they stay encrypted on a data server and on the way there). E1 does not cover the database (ADR-019 C4).

## Problem

Only the decrypting reader and the upload writer touch stored files. A copy needs the stored bytes as they are, and a copy or a repair must be proven good before it counts.

## Outcome

- A copy is byte for byte what the main server stores.
- Nothing counts, and nothing replaces anything, before it passes the same authentication a normal read applies.

## Scope

### Included
- Reading stored bytes; checking a candidate against the record (every chunk, the last-chunk mark, the length); durable, atomic install on either side; clearing the "unavailable" mark after a good repair on the main server.

### Excluded
- Deciding what to copy or repair (05, 07), transport (08), key or format changes, writing to a read-only replica database.

## Acceptance Criteria

**AC-1: Stored form handed out unchanged**
Given a committed or retained file
When its stored form is requested
Then the bytes equal the stored file and nothing is decrypted to disk

**AC-2: Candidate checked**
Given a candidate with a flipped bit, a missing last chunk, extra bytes, another file's bytes, or a correct copy
When it is checked against the record
Then only the correct copy passes, and a rejected candidate changes nothing

**AC-3: Install is all or nothing**
Given an install that is cut at any point
When the files are looked at afterwards
Then no partial file counts as present, and an installed file was made durable before it was reported

**AC-4: A good copy is never overwritten**
Given a stored file that passes its check
When another candidate is offered for it
Then the stored file stays as it is

**AC-5: Repair clears the mark**
Given a file marked unavailable on the main server because it is damaged or missing
When a passing candidate is installed
Then it reads back with the original content hash and the mark is cleared

**AC-6: Not for files in motion**
Given a file still being uploaded or being removed by garbage collection
When a candidate is offered for it
Then it is refused and nothing is reported as damaged (AC-80)

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | stored form of files of 0 bytes, one chunk and many chunks | equal bytes |
| AC-2 | the five candidates | only the good one passes |
| AC-3 | install cut before and after the durable step | nothing partial counts |
| AC-4 | offer over a good file | unchanged |
| AC-5 | damaged and missing file repaired on a real volume and database | hash equal, mark cleared |
| AC-6 | uploading and collected rows | refused, no finding |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests; owner's testing direction | - | - | |

## Constraints

- One verification path: the reader's chunk authentication; no second decrypt path and no new digest (ADR-006, ADR-019).
- No transaction held across file work; ids only in logs.

## Insertion points (existing code)

`src/components/04_blobstore/src/reader/` (file and finding), `scrub/verify.rs`, `writer/`, `path.rs`, `gc_sweeper/`. Today no statement clears `unavailable_at` (searched 2026-12-03), although the component description says a clean re-read or reinstate does.

## Risks & Mitigation

**Risk 1: Replacing a file under a running download**
- *Risk*: a reader sees a mix.
- *Mitigation*: replacement is atomic; only a failing file is replaced.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| 04 description and code disagree on clearing the unavailable mark | 04 owner | open | Low |
| E1 says everything on a data server is encrypted; the database is not (ADR-019 C4) | Owner | open | Medium |
