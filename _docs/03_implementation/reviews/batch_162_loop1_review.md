# Review, batch 162, loop 1: AZ-4512 and the D15 test-harness guard

**Verdict**: PASS after fixes (first pass: 4 important, 2 nits)

| finding | severity | outcome |
|---------|----------|---------|
| AC-6 said offers for files in motion are refused; the contract of AZ-4510 gives that rule to the callers, and a caller check races the rename | important (Spec-Gap) | fixed: AC-6 aligned with the contract and AZ-4515 AC-6; a race leaves at most an orphan file the orphan sweeper finds |
| A staged candidate leaked when an offer was cancelled mid-transfer | important (Bug) | fixed: drop guard `StageCleanup`; test `an_offer_cancelled_mid_transfer_leaves_no_staged_file`. A file left by a crash is still left (never read as the blob) |
| A held file with a read error (bad sector) could never be repaired | important (Bug) | fixed: an `Io` on the held file lets a fully checked candidate replace it; test `a_held_file_that_cannot_be_read_is_replaced_by_a_passing_candidate` |
| `KeyringTransfer` not implemented | important (Spec-Gap) | moved to its own task AZ-4538; sealing settled by the owner (D17: hybrid post-quantum HPKE) |
| The guard passes a server whose data sits in its `postgres` database | nit | accepted, the known gap of card D15 |
| A mark-clear failure after an install is an error although the file is installed | nit | no change: documented in the stored-form contract (the next offer returns `KeptHeld` and clears it) |

System scope: `src/components/04_blobstore/src/stored/mark_repo.rs` added to `scripts/ci/run-system-allowlist.txt` after
review: one `UPDATE blobs SET unavailable_at = NULL` by blob id on committed rows, the inverse of the listed
`reader/finding_repo.rs`; the blob id is the only input and comes from the file's own record.

Public repository: added lines scanned for addresses and secrets: none.
