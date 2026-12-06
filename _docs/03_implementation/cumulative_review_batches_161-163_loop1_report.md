# Cumulative review, batches 161-163 (loop 1)

Range `9f45174..bb72bd0` (batch 161: AZ-4510 ports and tables; batch 162: AZ-4512 stored-form operations and the D15
test-server guard; batch 163: AZ-4538 key ring sealing, the D18 SQL gate and the split of AZ-4511), one read-only
pass by an independent agent, findings checked by the parent.
**Verdict: FAIL** (0 Critical, 0 High, 4 Medium, 7 Low). One Medium is a bug in shipped code (fixed); one is an
Architecture item and two are design gaps on the key path; those three go to the owner as decisions D19 to D21, each
after its own independent second opinion. The owner chose option A for each; all three are built in batch 164 with AZ-4540, and the specs of AZ-4511,
AZ-4518, AZ-4521 and AZ-4540 were updated.

| # | Sev | Title | Outcome |
|---|-----|-------|---------|
| 1 | Medium | A data server whose key file was lost could never recover: the install skipped known ids and the start refused with `FileMissing` | Fixed: an install also writes the key file of a known id that is gone, from the ring it has just verified; test `the_next_install_restores_a_lost_key_file_of_a_known_id` |
| 2 | Medium | Architecture: 21 may not depend on 04 (`layering.py`), yet AZ-4511 has 21 call `generate_recipient_key_pair` and validate public keys, and AZ-4540 has 21 seal a second time with the same suite | Escalated: D19; owner chose A, built in batch 164 (who owns the bundle seal, key-pair generation and key validation) |
| 3 | Medium | Installed keys load only at the next start, yet AZ-4540 confirms them at once and AZ-4521 expects a fresh data server to start copying without a restart; a fresh data server's first start has no key check | Escalated: D20; owner chose A, built in batch 164 |
| 4 | Medium | The replication password changes at every bundle fetch, before the data server accepted the bundle: a refused bundle or a lost response breaks replication | Escalated: D21; owner chose A, built in batch 164 |
| 5 | Low | The `KeyGate` contract said "every enrolled data server"; AZ-4540 excludes servers that never confirmed | Fixed: contract doc comment aligned (`src/contracts/src/data_server/keys.rs`) and `ports.md` invariants |
| 6 | Low | A staged file could survive a cancel that came while the blocking job was creating it | Fixed: the job hands the file over through a one-shot channel and removes it itself when nobody receives it (arming the guard first would still race the blocking job) |
| 7 | Low | The cancel test passed without a staged file ever existing; the unreadable-file test fails as root | Fixed: the test waits for the staged file, then cancels; the other skips when a mode-000 file stays readable |
| 8 | Low | Gate 5 missed `.leak()` / `Box::leak`, which turn built text into the `&'static str` sqlx accepts | Fixed: pattern extended; test modules named `tests.rs` count as test code; `audit/src/detail.rs` (leak only in its test module) allowlisted; checked by hand on a sample tree |
| 9 | Low | A stray `#[doc(hidden)]` from the removed `explain_claim` hid `MediaLifecycle` | Fixed |
| 10 | Low | `01.key` or `+1.key` counted as key 1 | Fixed: only the plain decimal name counts |
| 11 | Low | Docs named AZ-4511 for key delivery, "0700 when created", and "batch 164" for D18 | Fixed (`keyring-transfer.md`, decisions D18, `ports.md` producers) |

Checked and found sound by the reviewer: an old ring cannot be replayed through a forged outer bundle (the ring only
travels inside it); a forged ring cannot add keys to a data server that holds keys (at least one known id must verify,
and the main server's key 1 never leaves its ring).

Not checked by the reviewer: builds and tests (the parent ran them in each batch); `x_wing`'s zeroizing on drop beyond
`hpke`'s `from_bytes`; Caddyfile and runbook edits.
