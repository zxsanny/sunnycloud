# Hand out, check and install a stored file in its encrypted form

**Task**: AZ-4512_stored_file_check_and_install
**Name**: Stored-form file operations
**Description**: The blob store hands out a file exactly as stored, by id and in byte ranges, checks a received one against the file's record, says when it lacks the key to check, and installs it without ever damaging a good copy
**Complexity**: 3 points
**Dependencies**: AZ-4510_data_server_contracts
**Component**: 04 blobstore
**Tracker**: AZ-4512
**Epic**: AZ-4508 (E-33)

**Owns**: requirement E1 for stored files (they stay encrypted on a data server and on the way there). E1 does not cover the database (ADR-019 C4).

## Problem

Only the decrypting reader and the upload writer touch stored files. A copy needs the stored bytes as they are, in pieces small enough for the public proxy path, and a copy or a repair must be proven good before it counts. A data server may also receive a file before it holds the key the file was wrapped with (ADR-019 D11); that is not damage.

## Outcome

- A copy is byte for byte what the main server stores, whichever holder it came from.
- Nothing counts, and nothing replaces anything, before it passes the same authentication a normal read applies.
- A file that cannot be checked yet because its key is not held is told apart from a file that failed.

## Scope

### Included
- Reading stored bytes by file id, whole or as a byte range; checking a candidate against the record (every chunk, the last-chunk mark, the length); a distinct "key not held" result when the record names a key id the local key ring does not hold; durable, atomic install on either side; clearing the "unavailable" mark after a good repair on the main server.
- `KeyringTransfer` moved to its own task AZ-4538 in batch 162 (the sealing construction waits for owner decision D17).
- The operations work the same on the main server and on any number of data servers, and do not depend on where a candidate came from (ADR-019 D8: today the only source is the main server; later other holders).

### Excluded
- Deciding what to copy or repair and from which source (05, 07), transport and the HTTPS range routes (08), the bundle and the rotation gate (D11, task AZ-4511), key or format changes, writing to a read-only replica database.

## Acceptance Criteria

**AC-1: Stored form handed out unchanged**
Given a committed or retained file
When its stored form, or any byte range of it, is requested by id
Then the bytes equal the stored file or that range of it, a range past the end is refused, and nothing is decrypted to disk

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
Then nothing is reported as damaged (AC-80). Refusing the offer is the callers' rule (AZ-4515 AC-6, AZ-4513), checked just before they offer: 04 reads no upload or collection state (`contracts/04_blobstore/stored-form.md`). A collection that races an install leaves at most a file with no row, which the orphan sweeper finds (and removes in its `delete` mode). (Settled in batch 162 after the review; the contract of AZ-4510 already placed the rule with the callers.)

**AC-7: Key not held yet (D11, AC-80)**
Given a candidate, or a held file, whose record names a key id the local key ring does not hold yet
When it is checked
Then the result is "key not held", distinct from a failed check: nothing is reported as damaged, nothing is installed as counted and no held file is removed; once that key is held, the same check runs normally

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | stored form of files of 0 bytes, one chunk and many chunks, whole and in ranges (first, middle, last, past the end) | equal bytes; past the end refused |
| AC-2 | the five candidates | only the good one passes |
| AC-3 | install cut before and after the durable step | nothing partial counts |
| AC-4 | offer over a good file | unchanged |
| AC-5 | damaged and missing file repaired on a real volume and database | hash equal, mark cleared |
| AC-6 | uploading and collected rows | no finding, no mark |
| AC-7 | record naming a key id missing from the ring, then the key added | "key not held", no finding; passes after the key arrives |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests; owner's testing direction | - | - | |

## Constraints

- One verification path: the reader's chunk authentication; no second decrypt path and no new digest (ADR-006, ADR-019). Checking therefore needs the key; a holder without the key cannot verify (a stored digest for that is later, `solution_draft02.md`).
- Stored bytes cross a CDN proxy that ends TLS on the public path (trial T4): only encrypted bytes and ids may leave through these operations.
- No transaction held across file work; ids only in logs.

## Insertion points (existing code)

`src/components/04_blobstore/src/reader/` (file and finding), `scrub/verify.rs`, `writer/`, `path.rs`, `gc_sweeper/`, `keyring/ring.rs` (lookup of a key id). Today no statement clears `unavailable_at` (searched 2026-12-03), although the component description says a clean re-read or reinstate does.

## Risks & Mitigation

**Risk 1: Replacing a file under a running download**
- *Risk*: a reader sees a mix.
- *Mitigation*: replacement is atomic; only a failing file is replaced.

**Risk 2: A missing key read as damage**
- *Risk*: after a key rotation the admin made current before a data server held the key (D11 override), every new file there looks corrupt and is fetched again or reported.
- *Mitigation*: AC-7: the key id is looked up before chunk authentication, and a missing key is its own result.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| 04 description and code disagree on clearing the unavailable mark | 04 owner | open | Low |
| E1 says everything on a data server is encrypted; the database is not (ADR-019 C4) | Owner | open | Medium |
