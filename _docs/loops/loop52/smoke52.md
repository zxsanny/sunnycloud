# Loop 52 smoke: deleting old versions no longer reads the whole file table

SMOKE: PASS (agent-verified)

Checked on rig with scratch databases, 2026-12-28 (removed afterwards):

- [x] all 50 migrations apply, revert and apply again
- [x] with the shipped migrations 500 revisions are deleted in 10 to 20 ms at 20,000 files and 12 to 31 ms at 200,000
- [x] lint, the full run with coverage (5,003 tests), the vault (301), test-clock (310) and test_hold (8) legs pass

The first coverage run failed one test, `a_10_mb_frame_is_rejected_and_the_client_reconnects_and_stays_usable` (settings window, no
database): a request reached its limit of 5 s. Alone it passed 20 of 20, and the second full run passed. The cause was not proven.

## For the operator

Nothing here.
