# Admin marks a machine as a data server

**Task**: AZ-4511_data_server_enrolment
**Name**: Data server enrolment and credential
**Description**: The admin marks a machine as a data server, which gets its own credential; the credential can be listed and revoked and is never a user's sign-in
**Complexity**: 3 points
**Dependencies**: AZ-4510_data_server_contracts
**Component**: 21 data_server
**Tracker**: AZ-4511
**Epic**: AZ-4508 (E-33)

**Owns**: requirement P1 (the admin marks machines as data servers). That each marked machine then holds a full copy is checked by tasks AZ-4513 and AZ-4521.

## Problem

The main server has no notion of another machine that may read every stored file. Using a user's or the media worker's credential would give the wrong rights and could not be revoked on its own.

## Outcome

- The admin enrols, lists and revokes data servers.
- A data server proves itself with a credential of its own; nothing else is accepted as one.

## Scope

### Included
- Enrolment, authentication, revocation, last-contact record, audit events.
- Credential form, rotation and loss handling as answered for OP-2.

### Excluded
- Routes (08), commands and wiring (13), choosing which folders a machine keeps (P2), more than one data server's placement rules.

## Acceptance Criteria

**AC-1: Enrol**
Given an administrator
When a machine is enrolled as a data server
Then the credential is shown once, only a hash of it is stored, the machine is listed with its enrolment date, and the action is audited with ids only

**AC-2: Only that credential**
Given an enrolled data server
When authentication is tried with its credential, a user session, a device token, the media worker token, an unknown value and an empty value
Then only its own credential is accepted and every refusal looks the same

**AC-3: Revoke**
Given an enrolled data server that is connected
When the admin revokes it
Then within 5 seconds nothing more is accepted from it (as AC-21 for devices)

**AC-4: Never by a user**
Given any signed-in user without administrator rights, or a device token
When enrolment, listing or revocation is attempted
Then it is refused and nothing changes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | enrolment on a real database | one record, hash only, audit row |
| AC-2 | authentication matrix of six credential kinds | one accepted, five refused alike |
| AC-3 | revoke with the injectable clock | refused within 5 s |
| AC-4 | non-admin callers | refused, no row |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests; owner's testing direction | - | - | |

## Constraints

- Credentials are never logged or printed twice; secrets by file only.
- Business rules live here; 11 and 12 only call them.

## Insertion points (existing code)

New component; precedent `src/components/08_media_jobs/src/worker_auth.rs` (digest and constant-time compare), `sc_ids` token hashing, `sc_audit`.

## Risks & Mitigation

**Risk 1: A stolen credential reads every stored file**
- *Risk*: the bytes are encrypted, but sizes and volume leak, and repair offers could be sent.
- *Mitigation*: revocation, last-contact visible, repairs verified (04, task AZ-4515).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: data server enrolment and credentials (D3) | Security audit | open | High |
