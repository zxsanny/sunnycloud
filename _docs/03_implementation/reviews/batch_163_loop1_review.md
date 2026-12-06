# Review, batch 163, loop 1: AZ-4538 key ring transfer

**Verdict**: PASS after fixes (first pass: 1 important, 2 nits)

| finding | severity | outcome |
|---------|----------|---------|
| A data server started without complaint when a key file its key check vouches for was gone: `KeyRing::load_folder` loaded the files present only, so reads under the lost key failed later with `KeyUnavailable` | important (Bug) | fixed: an id the key check holds without its key file is `FileMissing` at start (installs write key files before the key check, so a missing one was lost afterwards); test `a_committed_key_file_that_is_gone_refuses_the_start` |
| An older sealed ring delivered again sets the data server's current key id back: the seal's HPKE `info` is a fixed label and `install_sealed_ring` writes the ring's current id as received | nit (Security) | moved: AZ-4540 (the bundle, split from AZ-4511) states the sealed ring travels only inside its versioned bundle, whose `info` binds the version and the data server id |
| A key folder made by hand kept its mode; 0700 was applied only when the install created it | nit (Security) | fixed: an existing folder is set to 0700 too |

Checked and found sound:

- Sealing: the suite id byte is the AAD, the fixed label is `info`, and every key in the opened ring must verify
  against the enclosed key check file before anything is read or written. Damaged, short, foreign and wrong-key
  seals are all `Rejected` (AC-1 test covers each byte region).
- All-or-nothing: key files first, each written to a temporary file, synced and renamed, then `.keycheck` (the commit
  point), then `current`. A key file the key check does not know is ignored at start, so a cut install loads the
  previous set (AC-3 tests on both sides of the commit point).
- The migration pair: the up migration widens the check to 1,216 bytes; the down migration fails on purpose while a
  1,216-byte key is stored, so a revert cannot drop keys. `check-migrations.sh` on a throwaway database: 20 migrations
  applied, reverted and re-applied.
- Dependency: `hpke =0.15.2` without default features; `x25519` is required for `XWingRejectNonContrib`
  (hpke `src/kem.rs`). 12 new crates; `audit.sh` OK.

Hand-offs written into specs: AZ-4521 (the key folder setting, `with_key_folder`, `generate_recipient_key_pair`,
`KeyDoctorCheck` on a data server); AZ-4540 (replay through the bundle only).

Public repository: added lines scanned for addresses and secrets: none.
