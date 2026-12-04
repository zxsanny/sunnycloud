# The main server's routes for a data server

**Task**: AZ-4516_data_server_routes
**Name**: Data server routes
**Description**: Public API routes through which an enrolled data server reads what exists, fetches stored files, reports and sends repairs, all over connections it opens
**Complexity**: 3 points
**Dependencies**: AZ-4511_data_server_enrolment, AZ-4513_copy_engine, AZ-4515_damaged_file_repair
**Component**: 11 http_api
**Tracker**: AZ-4516
**Epic**: AZ-4508 (E-33)

**Owns**: requirement D3 (the data server dials out to the one main server, with the project's own protocol).

## Problem

The media worker routes are on an internal listener of one host. A machine on another network needs routes on the public name, which must open nothing to anyone else.

## Outcome

- Every exchange of copy, report and repair works over connections the data server opens to the public name.
- No user or worker credential reaches these routes, and the data server credential reaches nothing else.

## Scope

### Included
- Delivery only: bind, authenticate, one business call, map; resumable transfer; OpenAPI entries; the generated cross-account and origin matrices.

### Excluded
- Business rules (21), the database replication link, TLS and proxy setup, any route on the worker listener.

## Acceptance Criteria

**AC-1: Only a data server**
Given each data server route
When it is called with no credential, a user session, a session bearer, a device token, the worker token and a revoked data server credential
Then all are refused, and an unread request body is not read

**AC-2: Nothing else opens**
Given a valid data server credential
When it calls user, admin, share and worker routes
Then 0 calls succeed

**AC-3: Pieces and resume**
Given a large file and the body limit of the public proxy path
When it is fetched or offered as a repair and the connection drops
Then it continues in pieces within that limit without starting over

**AC-4: Dial-out only**
Given a data server on a network the main server cannot reach
When copy, report and repair run
Then all of them work with connections opened by the data server

**AC-5: No secrets cross**
Given any response, error or log of these routes
When inspected
Then it carries stored (encrypted) bytes and ids, never plaintext, key material or the credential

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | credential matrix per route against fake ports | refused |
| AC-2 | route registry: auth class of every other route | data server class matches none |
| AC-3 | resume and piece size handling | continues, within limit |
| AC-5 | response and error mapping | no secret fields |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-4 | recorded once during the drill (17) | direction of every connection | all outbound from zxstation | |

## Constraints

- Under `/api/v1`, documented in OpenAPI, additive only (AC-64); the existing route/OpenAPI parity and generated matrices must cover the new operations (AC-58, AC-59).
- The route set follows the contract of task AZ-4510; no handler logic.

## Insertion points (existing code)

`src/components/11_http_api/src/registry/` (route table, `classes.rs` for auth and body classes), `auth/layer.rs`, `services.rs`.

## Risks & Mitigation

**Risk 1: A new unauthenticated surface on a public host**
- *Risk*: probing of the credential.
- *Mitigation*: authentication before any body, refusals alike, refusals counted and visible.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: public routes that export every stored file to one credential | Security audit | open | High |
| The public path goes through a proxy service with a request body limit and unmeasured speed | task AZ-4509 | open | Medium |
