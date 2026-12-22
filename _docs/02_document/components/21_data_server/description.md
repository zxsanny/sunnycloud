# 21 Data server

**Status**: accepted with ADR-019 (2026-12-05). This description covers the copy slice (tasks AZ-4510 to AZ-4521). Takeover waits on the deferred points OP-7 to OP-10 (tasks AZ-4522 to AZ-4525). Optional: an installation without a data server never uses it.

## 1. High-Level Overview

**Purpose**: Owns the rules that exist only when other machines keep full copies: which machines are data servers, how one enrols, how keys reach it, what each still has to copy, when a copy may be removed, how much space may be used, how a damaged file is restored from the other side, how far behind each copy is, and how an alarm reaches the owner. An installation has one main server and zero or more data servers (D8).

**Architectural Pattern**: Server component behind `contracts` ports (ADR-015), used in two roles of the same `sunnycloud` release: the **main server** role (issues join codes, answers enrolled data servers, seals key bundles, accepts repairs, collects reports) and the **data server** role (enrols, pulls, verifies, delays removals, reports, checks in).

**Single responsibility**: "Keep verified, complete copies on other machines." Later also "control which site may change data" (takeover, deferred).

**Upstream dependencies**: helpers config, error, clock, audit, ids_hashing, db; `contracts` ports of 04 (stored-file operations, key ring export and key check), 05 (epoch bump, later for the switch). Public-key sealing only through 04's `KeyringTransfer` port (`seal_ring`, `install_sealed_ring`, `new_recipient`, `check_recipient`; D19): 21 has no `hpke` dependency (`scripts/ci/layering.py` allows it in 04 only). The SCRAM-SHA-256 verifier of the replication password is made in 21 with the workspace `hmac`, `sha2`, `base64` and `getrandom` (D21). It imports no component crate.

**Downstream consumers**: 11 (data server routes and the replication tunnel route), 12 (composition, commands, run loop), 07 (health aggregation), 16 web_app (admin page, through 11).

## 2. Scope

**In**: join codes, enrolment, data server tokens (list, rotate, revoke; revoking also cuts replication); the data server's key pair and the sealed key bundle; the key rotation gate; who may open the replication tunnel; the list of files still to copy; copy bookkeeping on the data server; removal delay, mass-delete freeze and the account-deletion exception; dated database copies; space limit; repair in both directions; self-check of copies on the data server; copy and database lag, alarms and the outside check-in.

**Later** (deferred, ADR-019 OP-7 to OP-10): readiness to take over, takeover, fencing a returned main server, switching back.

**Out**: file format, encryption and verification of one blob (04); database replication itself (PostgreSQL); HTTP routing and byte forwarding (11); command parsing and wiring (12); user identity (01); trash (step 2); placing files on a subset of machines or a pool that adds space; client apps.

## 3. Internal Interfaces (behaviour; signatures belong to the contract written by task AZ-4510)

| Interface | Role | Does |
|---|---|---|
| Enrolment | main | the admin adds a data server on the admin page and gets a one-time join code (`sc_dsj_` + 256 random bits, single use, 15 minutes by default); the data server exchanges it with its public key (checked by 04's `check_recipient`) for its own token (`sc_dsv_` + 256 random bits); only hashes are stored; the join creates its replication login and slot first, then enrols the row in one statement, so a failure leaves the code usable and no half-enrolled row; refused joins look alike and are counted; list, rotate (recorded only), revoke (row first, then the replication login and slot removed); audited with ids only (AZ-4511, `MainEnrolment`) |
| Join | data | at setup, makes its own key pair (04's `new_recipient`; the seed is kept before the exchange), exchanges the join code, keeps its id and token; on a rotation keeps the previous token until a request with the new one is accepted, so it never holds only a refused token; folder 0700, files 0600 (`DataServerCredentials`; the HTTP call is AZ-4516/AZ-4521) |
| Authenticator | main | accepts only an enrolled, unrevoked data server token made under the database epoch in force, checked against the row on every request (so a revoke is refused from its commit on); hands out a rotated token once and stops the old one at the new one's first use; records the last contact; a revoked server's tunnel closes within 5 s (`MainAuthenticator`) |
| Key delivery | both | 04 seals the key ring, the key check file and 21's extra bytes (a fresh replication password, the database certificate fingerprint, the takeover secrets) to the data server's public key, bound to its id and the bundle version (D19); the main server keeps only the password's SCRAM verifier as pending. The data server fetches the bundle on every connect, refuses an older or unanchored one, installs through 04, which reloads its running ring (D20), keeps the password as pending and confirms the version and the loaded key ids; the confirmation applies the verifier to the replication login and answers "live", and only then does the data server switch to the new password (D21) (AZ-4540) |
| Rotation gate | main | a new master key becomes current only after every enrolled data server confirms it (one enrolled before the database epoch in force cannot confirm again and does not count); the admin may override with a warning |
| Tunnel admission | main | admits the replication WebSocket only for an enrolled, unrevoked data server; the tunnel forwards only to the API's own database, where that server's replication login applies |
| Copy source | main | tells an authenticated data server what exists: committed files and retained replaced or deleted ones, in blob id order, each with its stored length from 04 and the main server as holder while its own copy is usable (the wanted list); hands out stored bytes through 04, whole or by byte range, only to an enrolled data server and never for an upload in progress (AZ-4513, `MainCopySource`) |
| Copy engine | data | each step (on the run loop's interval, AZ-4521) pages the wanted list from where the last one stopped, looks at no more than its scan budget of listed files, never moves its position past a file it could not count (so the next step tries it first), skips files its volume holds, counts files whose key its ring lacks as waiting for key without fetching them, pulls the missing ones by id in byte ranges from the listed holders in order (the next one takes over at the same byte), keeps received ranges in an owner-only staging folder so a cut transfer resumes, also after a restart, and counts a file only once 04's `offer` installed it or kept a passing copy; at most the configured lanes at a time; stops before the space limit or free-space floor and resumes when there is room; an unreachable or refusing main server pauses it with growing waits (D22; AZ-4513, `CopyEngine`) |
| Removal keeper | data | walks its held copies against the replica, marks a copy whose file the main server no longer keeps as waiting from that moment on its own clock, and removes it only after the delay; a file that comes back stops waiting; holds everything while the replica is behind, unreadable or empty, and holds removals while the clocks differ by more than an hour; freezes all removals when the threshold of user files is seen gone within the window, until the admin releases it or keeps the files (operator command, AZ-4521); erases an account carrying the deletion mark at once, also during a freeze. The copy engine records each copy's account and kind in owners files before offering it (D23). Bookkeeping is owner-only files (AZ-4514, `RemovalKeeper`) |
| Dated copies | data | keeps a daily database copy for the removal delay plus 7 days |
| Repair | both | the main server lists the committed files its reader or scrub marked damaged or missing (never an upload or a file being collected); each data server pages that list and offers its own copy only when it passes its check under a key it holds; the main server takes an offer only while the file is still marked, installs it through 04 only when it passes and the held file does not, and audits `blob_repaired` with the blob and data server ids; an offer comes in pieces of at most 64 MiB (inside the proxy's body limit), staged on the main server and resumed from the staged length after a cut; the file is checked and installed once all pieces are there, one completion at a time, so a second data server's offer is refused (AZ-4515, AZ-4516, `MainRepairIntake`, `CopyEngine::repair_step`); the main server leaves files of an account being deleted out of the wanted list and the handout (AZ-4516) |
| Self-check | data | walks its held copies against the replica's records at a paced rate (a bytes budget per step); a copy under a key it does not hold is "waiting for key", never damage; a damaged one is fetched again from the holders the wanted list names through the copy engine's own transfers and counts again only once 04 installed a passing copy; with no good holder it stays as it is and is reported; a gone copy is fetched again by the copy step (AZ-4515, `CopyEngine::self_check_step`) |
| Status and check-in | both | files and bytes missing, database lag, alarms; every minute calls the machine's own check-in address with "all well" or alarm codes and counts |

## 4. Rules

- A file counts as held only after 04 has verified it against its record and it is durable.
- A verified copy is never overwritten; it is replaced only after it fails its own check.
- A file whose key the data server does not hold yet counts as "waiting for key", never as damaged.
- An empty, failed or partial view of the main server's files is no information, never a removal.
- Removals wait 30 days on the data server's own clock (floor 7 days). They also wait while its clock and the main server's differ by more than an hour, or while its database copy is behind (D12).
- 200 or more distinct user files removed within a rolling 24 hours freezes every removal and raises an alarm; previews and transcodes do not count. The admin releases or keeps (D12).
- A deleted account is erased on every data server within 15 minutes (AC-27), also during a freeze, and only on an explicit account-deleted mark, never on rows merely missing (D13). An offline data server erases when it returns.
- Exactly one site accepts changes. Nothing switches by itself.
- A status that cannot be evaluated never reports "all well". The check-in address of one machine is never copied to another.
- No transaction is held across a transfer, a tunnel or file work.

## 5. Data Owned

On the main server: one table, `data_servers`, with one row per data server from "added" to "revoked" (name, state, join code hash and expiry while waiting, token hash and a pending token hash during a rotation, public key, last sealed and last confirmed bundle versions and key ids confirmed, the pending replication verifier with its version and the live password version (D21), replication login and slot, last contact; AZ-4510, AZ-4540). On each data server: its own bookkeeping (what it holds, what waits for removal and since when, freeze state, dated copies), timed by its own clock, because its replica database is read-only and replicated. What it holds is its volume itself (04's `stored_len`; only a verified `offer` installs a file); a cut transfer keeps its received bytes in `<staging root>/<data server id>/<blob id>.part` (folder 0700, files 0600); the key state (bundle version, replication passwords, fingerprint) is kept per enrolment in `<state root>/<data server id>/`; the position in the wanted list and the pause after an outage are kept in memory only (D22). Under `<book root>/<data server id>/`: `owners/<account id>` (one line per held copy: blob id and kind, D23), `waiting` (copies whose file is gone, with their first-seen time and kind, or kept by the admin), `stop` (the mass-deletion stop) and `released` (the last release). `clear_old_enrolments` removes the folders of earlier enrolment ids under the state, staging and book roots (AZ-4514). Shape: `contracts/21_data_server/ports.md` § Storage. The serving-authority state arrives with takeover. Migration domain word: `dataserver`.

## 6. Configuration

All typed through helper 01; secrets by file only. Removal delay (`30d`, floor `7d`), mass-delete threshold (`200`) and window (`24h`), clock difference limit (`1h`), removal scan budget (`10000`) and page (`500`) (removal settings are constructor values until AZ-4521 types them), dated copy keep (`37d`), join code expiry (`15m`; a constructor setting until AZ-4521 types it), space limit and free-space floor (asked at install), copy lanes (`2`), range size (`16 MiB`, at most `64 MiB` inside the proxy's 100 MB body limit), wanted page size (`500`), first and longest pause after an outage (`30s`, `30m`), self-check bytes per step (`512 MiB`) (copy settings are constructor values until AZ-4521 types them), self-check interval, copy and database lag alarm thresholds (database: alarm past one minute, S1-9), transfer concurrency, the main server's address on a data server (default its public web address; may point at a private path), the check-in address (a secret file per machine, optional).

## 7. Security Notes

The data server token is separate from every user and worker credential and opens only the data server routes and the replication tunnel. The main server stores only its hash. Stored bytes travel encrypted as stored, and no plaintext file travels through this component's routes. The key ring, the key check file, the replication password and the takeover secrets travel only inside a bundle sealed to the data server's own key pair (D11, D19); the main server never stores the replication password, only its SCRAM verifier while the bundle waits for its confirmation (D21): its private key never leaves the data server, so a stolen token yields encrypted files only, and a proxy that ends TLS (trial T4) sees nothing readable. The data server holds the master key and a readable database (ADR-019, accepted risk, `revisit-security`); its key, private key and database are readable only by its own system account and the administrator (D10). A compromised main server already has every key. Logs carry ids only.

## 8. Tests

Tests of this component's own rules (owner's testing direction, 2026-12-02): join code single use and expiry, authentication and revocation, the rotation gate and its override, "waiting for key" versus damaged, copy planning and resume, space limit, removal delay, clock and lag holds, mass-delete freeze, the account-deletion exception, repair decisions, lag, alarm and check-in computation. Replication, the tunnel, installation and sealing on real machines are checked once by hand and recorded; no infrastructure or integration-layer suite.

## 9. ACs and checks

S1-1 to S1-4, S1-6, S1-7 and S1-9 of `step1-second-data-server.md` in the copy slice; S1-5 and S1-8 wait for takeover. Owned one each by the tasks of the step (`_docs/02_task_plans/multi-machine-storage/scenarios.md`). Project criteria touched: AC-21, AC-22, AC-27, AC-41, AC-43, AC-59, AC-73, AC-80.

## 10. Risks

| Risk | Mitigation |
|---|---|
| A bug or clock on the main server removes good copies | own clock, delay, clock and lag holds, mass-delete freeze, empty view is no information |
| A replica being rebuilt looks like "everything deleted" | same rule; covered by a test |
| A data server offline during a key rotation | rotation gate; after an override it counts "waiting for key", never damage |
| A restored main database revives a revoked enrolment | every enrolment records the database epoch; the epoch bump of the restore procedure makes all earlier enrolments refused; data servers enrol again and rebuild |
| A stolen token | encrypted files and their list only; revoke cuts the routes and replication |
| A data server compromise exposes everything | accepted (D6); safeguards of ADR-019 and D10; re-checked by the next security audit |
| Two sites accept changes | no automatic switch; one serving-authority rule and the fence arrive with takeover (OP-7) |
| The component grows into a general cluster manager | one main server, copies only, no election, no placement |

## 11. Lent computers (loop 14, ADR-023)

A computer of a member that keeps encrypted copies and nothing else: no key, no name, no database. It is a kind of its own beside
the data server, with its own tables (`storage_*`), token and routes; the two share only the repair staging and decision
(`copy/intake.rs`), the sending side of an offer (`copy/send.rs`) and the outbound https client.

| Folder | Runs on | Owns |
|---|---|---|
| `lending/` | main server | who may lend, the join code, the token, removal |
| `lent/` | main server | which computer gets which file, hand-outs, proofs, erase orders, the mass-deletion stop; one step a minute |
| `lender/` | the member's computer | joining, copying, answering, erasing, checking its own disk, bringing a copy back |

Every file gets a copy on the computers of two different people when two exist, one otherwise. Contract:
`contracts/21_data_server/storage_machines.md`. No file leaves the main server; that is AZ-4746.
