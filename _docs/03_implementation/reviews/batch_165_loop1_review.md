# Review, batch 165, loop 1: AZ-4511 data server enrolment and tokens

**Verdict**: PASS after fixes (first pass: 1 important, 3 open points from the worker closed by the parent)

| finding | severity | outcome |
|---------|----------|---------|
| Every accepted authentication wrote `last_contact_at`: a data server makes a request per file while copying, so each request added a row update and its WAL, which replication then ships to the data servers | important (Performance) | fixed: the contact moves only when it is 30 seconds old or more; test `last_contact_moves_only_when_it_is_thirty_seconds_old` |
| AC-6 "listed as needing a new enrolment" was not shown (no contract field) | important (Spec gap) | fixed: `DataServerView::needs_new_enrolment` (contract), same rule as `authenticate`; asserted in the restore test |
| `sc_ids` had no data server token kind; 21 used `Setup` as a stand-in label | nit | fixed: `TokenKind::DataServerJoinCode` (`sc_dsj_`) and `DataServerToken` (`sc_dsv_`), the prefix table test extended |
| An invalid name on `add` was `Unexpected` (a 5xx) | nit | fixed: `EnrolmentError::InvalidName`; test `an_empty_or_too_long_name_is_refused_as_invalid_and_adds_nothing` |
| A rotated token can be minted again by a concurrent request with the old token; a data server that stored the earlier one would then hold a token no row knows | nit (Bug, wiring) | moved: AZ-4521 keeps the previous token until the new one is accepted once and falls back to it (the previous token works until the new one is first used) |

Checked and found sound:

- Join order: key check, code read, epoch read, `ReplicationAccess::create`, then one statement enrols only if the code
  is still unused and unexpired, with the audit row; no transaction spans a port; a failure leaves the code usable; a
  login made for a code that lost a race is left for AZ-4518's sweep (already in its scope).
- Authentication: prefix check before any lookup, constant-time compare of both hashes, one `Forbidden` for every
  cause; enrolments older than the database epoch refused (fail closed when absent).
- Revoke clears every credential and the pending replication verifier (D21) in one statement, then asks the port to
  remove the login and slot.
- Statements in system scope from one reviewed file; no SQL text built at run time; owner-only credential files on the
  data server (0700 folder, 0600 files, temporary name, sync, rename).

Public repository: added lines scanned for addresses and secrets before the commit.
