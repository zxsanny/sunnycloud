# Review, batch 164, loop 1: AZ-4540 key delivery, with D19 to D21

**Verdict**: PASS (no blocking finding; 2 nits accepted and recorded)

Read by the parent: the 04 changes (`KeyringTransfer` v2, reload in place), the 21 delivery and receiver code, the
SQL statements of `delivery/key_repo.rs`, the migration pair, the contract changes.

| finding | severity | outcome |
|---------|----------|---------|
| A late confirmation of an older version sets `confirmed_bundle_version` back (the key ids it stores are still the ones the running ring holds) | nit | accepted: bookkeeping only; nothing reads it for a decision; noted for AZ-4511's list |
| Malformed extra bytes are refused after 04 has already installed and loaded the bundle's keys | nit (Security) | accepted by D19: the keys are genuine and anchored by the data server's own key check; 21's state (version, passwords, fingerprint) does not change; docs say so |

Checked and found sound:

- One seal (D19): 21 has no `hpke`; `layering.py` bans it outside 04. `info` binds the data server id and version, so
  another server's or another version's bundle is `Rejected` and writes nothing (tests in `transfer_context.rs`).
- Reload in place (D20): readers clone an `Arc` under a read lock; the install swaps the ring under its install lock
  after `current` is committed; a reload failure keeps the old ring and is `Unexpected`; `load_and_verify` never
  replaces a ring an install stored. Test: the same keyring unwraps under the new id right after the install.
- Apply on confirm (D21): staging refuses a version not newer than the pending or live one; `confirm` applies the
  verifier only for the pending version, outside any transaction, then clears the pending verifier only if it is
  still that version's, so a newer seal's verifier survives. A failed apply records nothing and a retry re-applies
  (idempotent). Revoke between apply and record: the login is gone with the revoke. A lost "live" reply: the next
  confirm of the same version answers live without applying.
- SCRAM-SHA-256 verifier: PBKDF2 one block on workspace `hmac`/`sha2`, checked against a vector made with Python's
  standard library; no new crate (`Cargo.lock` gains edges only).
- Migration `20261206110000`: additive; the check keeps the verifier and its version together and empty on revoked
  rows; `check-migrations.sh` on a throwaway database: 21 migrations applied, reverted and re-applied.
- Every statement runs in system scope from the reviewed repository file; no SQL text built at run time (gate 5).

Hand-offs written into specs: AZ-4511 (key pair and key check through the port, `create` without password, revoke
clears the pending verifier, the list reads `confirmed_bundle_version`); AZ-4518 (`set_verifier`, re-password only;
certificate renewal ordering); AZ-4521 (fetch before keys, re-confirm a pending password at start with the loaded ids,
switch on "live").

Public repository: added lines scanned for addresses and secrets before the commit.
