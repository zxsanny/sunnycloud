# A damaged file is restored from the other machine

**Task**: AZ-4515_damaged_file_repair
**Name**: Repair in both directions
**Description**: A file the main server loses or finds damaged is fetched back from the data server and verified; the data server finds its own damaged copies and copies them again
**Complexity**: 5 points
**Dependencies**: AZ-4512_stored_file_check_and_install, AZ-4513_copy_engine
**Component**: 21 data_server
**Tracker**: AZ-4515
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-3.

## Problem

Today a damaged file on rig is reported and stays damaged until the operator restores it from a backup. A copy that is never re-checked may be damaged without anyone knowing.

## Outcome

- Damage on either side heals from the other, only through verified bytes.
- Damage that cannot be healed is named, and nothing is destroyed.

## Scope

### Included
- Telling the data server what the main server needs, offering and accepting a repair, the data server's periodic self-check, reporting what cannot be repaired.

### Excluded
- Verification and install of one file (04), routes (08), repair of database damage, repair from any other source.

## Acceptance Criteria

**AC-1: Main server repaired (S1-3, first half)**
Given a file damaged or missing on the main server, found by a read or by the scrub, and a good copy on the data server
When the repair has run
Then the file downloads with its original content hash, and the repair is audited with ids only

**AC-2: Copy repaired (S1-3, second half)**
Given a copy damaged or lost on the data server
When its self-check runs
Then the copy stops counting, is fetched again from the main server and counts only after verification

**AC-3: Nothing to repair from**
Given the data server has no copy, or its copy also fails
When a repair is wanted
Then the file stays unavailable as today, it is reported as unrepairable on both sides, and nothing is deleted or overwritten

**AC-4: Unwanted or bad offers**
Given an offer for a file the main server does not consider damaged, or an offer that fails verification
When it arrives
Then it is refused and the stored file is unchanged

**AC-5: Data server away**
Given damage while the data server is off
When users meet the file
Then it behaves as today, with no server error on listings (AC-73), and is repaired after the data server returns

**AC-6: Files in motion**
Given uploads and garbage collection in progress
When either side checks files
Then none of them is reported damaged or offered for repair (AC-80)

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | damaged and missing file, real volumes and database | healed, hash equal, audit row |
| AC-2 | self-check on a flipped bit and a removed copy | uncounted, re-fetched |
| AC-3 | both sides bad | unrepairable, both files untouched |
| AC-4 | unwanted and bad offers | refused |
| AC-5 | offline then online | repaired later |
| AC-6 | concurrent upload and collection | no finding |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-2 | covered by the pipeline component test (13) | repair end to end | healed | S1-3 |

## Constraints

- The main server cannot open a connection to the data server: every exchange is started by the data server.
- The self-check is rate-limited like the existing scrub.

## Insertion points (existing code)

`src/components/04_blobstore/src/reader/finding.rs` (`Corrupt` / `BlobMissing`, where a repair starts), `scrub/`, `inventory.rs`, `health.rs`.

## Risks & Mitigation

**Risk 1: A false finding triggers a replacement**
- *Risk*: a read error on a sound disk looks like damage.
- *Mitigation*: the main server re-checks the file before replacing it; a passing file is never replaced (04).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Accepting bytes from another machine is a new write path into the main server | Security audit (revisit-security) | open | Medium |
