# A damaged file is restored from another holder

**Task**: AZ-4515_damaged_file_repair
**Name**: Repair in both directions
**Description**: A file the main server loses or finds damaged is fetched back from any data server that holds a good copy and verified; each data server finds its own damaged copies and fetches them again from a holder in its source list
**Complexity**: 5 points
**Dependencies**: AZ-4512_stored_file_check_and_install, AZ-4513_copy_engine
**Component**: 21 data_server
**Tracker**: AZ-4515
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-3.

## Problem

Today a damaged file on rig is reported and stays damaged until the operator restores it from a backup. A copy that is never re-checked may be damaged without anyone knowing. An installation may have zero, one or several data servers (ADR-019 D8).

## Outcome

- Damage on either side heals from another holder, only through verified bytes.
- Damage that cannot be healed is named, and nothing is destroyed.
- A copy that cannot be checked because its key has not arrived yet is never treated as damage.

## Scope

### Included
- Telling the data servers what the main server needs; offering and accepting a repair from any data server, keyed by data server; the data server's periodic self-check; re-fetching a damaged copy from any holder in its source list (today the main server); reporting what cannot be repaired.

### Excluded
- Verification and install of one file (04), routes (08), key delivery (D11, task AZ-4511), repair of database damage, sources outside the source list, verification by a holder without the key (a stored digest for that is later, `solution_draft02.md`).

## Acceptance Criteria

**AC-1: Main server repaired (S1-3, first half)**
Given a file damaged or missing on the main server, found by a read or by the scrub, and a good copy on at least one data server
When the repair has run
Then the file downloads with its original content hash, and the repair is audited with ids only, including the id of the data server it came from

**AC-2: Copy repaired (S1-3, second half)**
Given a copy damaged or lost on a data server
When its self-check runs
Then the copy stops counting, is fetched again from a holder in its source list (today the main server) and counts only after verification

**AC-3: Nothing to repair from**
Given no data server has a copy, or every copy also fails
When a repair is wanted
Then the file stays unavailable as today, it is reported as unrepairable on every side, and nothing is deleted or overwritten

**AC-4: Unwanted or bad offers**
Given an offer for a file the main server does not consider damaged (including one already repaired from another data server), or an offer that fails verification
When it arrives
Then it is refused and the stored file is unchanged

**AC-5: Data server away**
Given damage while every data server is off
When users meet the file
Then it behaves as today, with no server error on listings (AC-73), and is repaired after a data server returns

**AC-6: Files in motion**
Given uploads and garbage collection in progress
When any side checks files
Then none of them is reported damaged or offered for repair (AC-80)

**AC-7: Key not held is not damage (D11, AC-80)**
Given a copy on a data server whose record names a key id that data server does not hold yet
When its self-check runs, or the main server asks for a repair of that file
Then the copy is "waiting for key": it is not reported damaged, not removed, not fetched again and not offered as a repair until the key arrives and it passes verification

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | damaged and missing file, real volumes and database | healed, hash equal, audit row with data server id |
| AC-2 | self-check on a flipped bit and a removed copy | uncounted, re-fetched from a listed holder |
| AC-3 | all sides bad | unrepairable, all files untouched |
| AC-4 | unwanted, bad and second offers from two data servers | refused |
| AC-5 | offline then online | repaired later |
| AC-6 | concurrent upload and collection | no finding |
| AC-7 | self-check and repair request for a file under a key id missing from the ring | waiting for key, no finding, no offer |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-2 | covered by the pipeline component test (13) | repair end to end | healed | S1-3 |

## Constraints

- The main server cannot open a connection to a data server: every exchange is started by the data server.
- Verification is 04's chunk authentication and needs the key; a data server gets the key sealed to it (D11).
- The self-check is rate-limited like the existing scrub.

## Insertion points (existing code)

`src/components/04_blobstore/src/reader/finding.rs` (`Corrupt` / `BlobMissing`, where a repair starts), `scrub/`, `inventory.rs`, `health.rs`.

## Risks & Mitigation

**Risk 1: A false finding triggers a replacement**
- *Risk*: a read error on a sound disk looks like damage.
- *Mitigation*: the main server re-checks the file before replacing it; a passing file is never replaced (04).

**Risk 2: A missing key triggers repairs**
- *Risk*: after a rotation the admin made current over the gate, a data server sees every new file fail and floods the main server with refetches.
- *Mitigation*: AC-7; "waiting for key" is counted, never repaired.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Accepting bytes from other machines (any enrolled data server) is a new write path into the main server | Security audit (revisit-security) | open | Medium |
