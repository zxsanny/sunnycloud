# The main server's routes for data servers

**Task**: AZ-4516_data_server_routes
**Name**: Data server routes
**Description**: Routes on the main server's own web address through which a data server enrols, fetches its sealed keys, reads what exists, fetches stored files by byte range, reports and sends repairs, all over connections it opens; plus the admin routes to add, list, rotate and revoke data servers
**Complexity**: 3 points
**Dependencies**: AZ-4511_data_server_enrolment, AZ-4513_copy_engine, AZ-4515_damaged_file_repair
**Component**: 11 http_api
**Tracker**: AZ-4516
**Epic**: AZ-4508 (E-33)

**Owns**: requirement D3 (data servers dial out to the one main server, with the project's own protocol), and the file and enrolment part of the link of decision D8 of task AZ-4509 (built in, over the main server's web address).

## Problem

The media worker routes are on an internal listener of one host. A machine on another network needs routes on the main server's web address, which must open nothing to anyone else. D8 puts everything on that address: files by HTTPS byte ranges, and the database replication inside one authenticated WebSocket to the API (that tunnel route is task AZ-4518). There may be zero, one or more data servers.

## Outcome

- Every exchange of enrolment, keys, copy, report and repair works over connections the data server opens to the main server's web address, or to the private path an optional address setting names (task AZ-4517).
- No user or worker credential reaches the data server routes, and a data server token reaches nothing else.

## Scope

### Included
- Delivery only: bind, authenticate, one business call, map; OpenAPI entries; the generated cross-account and origin matrices.
- Enrolment exchange: join code and the data server's public key in, its token out (D9). The only data server route without a token; the code is the credential.
- Sealed key bundle: fetch on every connect and confirm the key ids held (D11).
- Copy: what exists and what is wanted, with the sources it may be fetched from (today the main server only); stored files by HTTPS byte ranges, resumable.
- Reports and repair offers in pieces within the public proxy's request body limit.
- Admin routes: add a data server (returns the join code once), list, rotate, revoke, and the override of the key rotation gate; admin rights only. From AZ-4511 (batch 165): `EnrolmentError::InvalidName` on add is a client error; `JoinRefused` (bad code or a public key the KEM refuses) is one answer; the list carries `needs_new_enrolment`.

### Excluded
- Business rules (21, task AZ-4511); the replication tunnel route, its closing on revoke, replication setup on both hosts, the history cap and the first base copy (task AZ-4518); TLS and proxy setup; any route on the worker listener.
- The admin page itself (web client): task AZ-4530.

## Acceptance Criteria

**AC-1: Only a data server**
Given each data server route other than the enrolment exchange
When it is called with no credential, a join code, a user session, a session bearer, a device token, the worker token, a rotated-out token and a revoked data server token
Then all are refused alike, and an unread request body is not read

**AC-2: Nothing else opens**
Given a valid data server token
When it calls user, admin, share and worker routes
Then 0 calls succeed

**AC-3: Byte ranges and resume**
Given a large stored file and the body limit of the public proxy path
When it is fetched, or offered as a repair, and the connection drops
Then the fetch continues from the last byte range received and the offer continues in pieces within that limit, neither starting over

**AC-4: Dial-out only**
Given a data server on a network the main server cannot reach
When enrolment, key fetch, copy, report and repair run
Then all of them work with connections opened by the data server

**AC-5: No secrets cross in the clear**
Given any response, error or log of these routes
When inspected
Then it carries stored (encrypted) bytes, ids and the bundle sealed to the requesting server, never plaintext, unsealed key material, a join code after its exchange, or a token after it was issued

**AC-6: Enrolment exchange**
Given the enrolment route
When it is called with a used, expired, revoked or wrong join code, or with a body larger than an exchange needs
Then it is refused alike, before any business work for an oversized body, and refusals are counted

**AC-7: Admin routes**
Given the admin data server routes
When a user without administrator rights, a device token or a data server token calls them
Then 0 calls succeed and nothing changes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1, AC-7 | credential matrix per route against fake ports | refused alike |
| AC-2 | route registry: auth class of every other route | data server class matches none |
| AC-3 | byte range parsing, resume and piece size handling | continues, within limit |
| AC-5 | response and error mapping | no secret fields |
| AC-6 | enrolment route: bad codes and oversized body | refused alike, counted |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-4 | recorded once during the drill (17) | direction of every connection | all outbound from zxstation | |

## Constraints

- Under `/api/v1`, documented in OpenAPI, additive only (AC-64); the existing route/OpenAPI parity and generated matrices must cover the new operations (AC-58, AC-59).
- The route set follows the contract of task AZ-4510; no handler logic. Every per-server route resolves the data server id from the token, never from the request.
- Nothing here changes behaviour for an installation with no data server: the data server routes refuse every caller.

## Insertion points (existing code)

`src/components/11_http_api/src/registry/` (route table, `classes.rs` for auth and body classes), `registry/admin/`, `auth/layer.rs`, `services.rs`.

## Risks & Mitigation

**Risk 1: A new surface on a public host**
- *Risk*: probing of the token or the join code.
- *Mitigation*: authentication before any body, refusals alike and counted, join codes long, single use and short-lived (D9).

**Risk 2: A large file through the proxy**
- *Risk*: the proxy's body limit or a dropped connection stops a transfer.
- *Mitigation*: byte ranges and pieces within the limit, resumed from where they stopped (AC-3).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: public routes that export every stored file to one token, and a public join route (D9) | Security audit | open | High |
| The service in front of the public name ends TLS (trial T4). Keys travel sealed (D11) and replication runs PostgreSQL TLS inside the tunnel (task AZ-4518, settled in AZ-4509 on 2026-12-05); the token, the list of what exists and the reports stay readable to that service, as user sessions and decrypted user files are today; the address setting avoids it where that matters | Parent, AZ-4509 | accepted as today | Medium |
| File speed between the two hosts through the proxy is not measured; carried by task AZ-4518 (AC-10) | task AZ-4518 | open | Medium |
| The admin page itself (web client) that shows the join code and the list, rotate and revoke actions (D9) | Parent | settled: task AZ-4530 (created 2026-12-05) | Medium |
| The enrolment, key and admin routes were added within the same 3 points; the estimate may be low | Parent | open | Low |

## Notes from the cumulative review of batches 164-166 (2026-12-06)

- **How a rotated token reaches the data server** (review finding 3). `MainEnrolment::authenticate` can hand back a newly minted token. Every data server route (the wanted list, stored bytes, key fetch and confirm, check-in) sets it in one response header, `Sunnycloud-Rotated-Token`, on the answer to the request that minted it. The header is never logged, and the route adds it to no other answer. The previous token stays valid until a request with the new one is accepted, so a lost answer does not lock the data server out.
- **How `password_live` reaches the data server.** The confirm route returns `Confirmed { password_live }` as its JSON body. The data server's `refresh_keys` reports it in `KeyRefresh.password_live` and keeps the pending password until it is `true`.
- **Leave out accounts being deleted** (review of batch 167). The wanted list (`21_data_server/src/copy/source_repo.rs` `WANTED`) still lists committed files of an account in state `deleting`, so a data server copies them and its removal step erases them again until the purge ends. Add `NOT EXISTS (SELECT 1 FROM accounts a WHERE a.id = b.account_id AND a.state = 'deleting')` to `WANTED` and `HANDOUT`, with a test.
- **Repair routes** (batch 168, AZ-4515): the needs page (`CopySource::needs_repair`) and the repair offer (`RepairIntake::offer`, body = the file's whole stored bytes). A large file's offer does not fit the proxy's 100 MB body limit in one request: stream the body through, or design ranged offers. `NotEligible` gets its own status, mapped to `LinkError::NotEligible` on the data server. Offers are serialized in the main server's process while the body is received, so the route needs a read timeout (or the intake serializes per file) so one slow data server cannot hold back the others.
