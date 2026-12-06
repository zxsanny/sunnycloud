# Review, batch 161, loop 1: AZ-4510

**Verdict**: PASS after fixes (first pass FAIL: 1 High, 2 Medium, 6 Low; all fixed in the batch)

| finding | severity | outcome |
|---------|----------|---------|
| A token rotation could not be built without keeping a raw token on the main server | High (Spec-Gap) | fixed: `rotation_requested_at`; `DataServerAuthenticator::authenticate` mints the new token, keeps its hash as pending and mints again if the pending one was never used |
| The rotation gate's admin override had nowhere to be stored | Medium (Spec-Gap) | fixed: table `data_server_key_overrides`, one row per master key id |
| The data-role port lacked join, key refresh, self-check and repair steps | Medium (Spec-Gap) | fixed: `DataServerRun::join`, `refresh_keys`, `self_check_step`, `repair_step` |
| Gate wording ("non-revoked") counted waiting servers | Low | fixed: "every enrolled data server (waiting and revoked ones do not count)" in code, ports doc and specs |
| Replication password held in a plain `String` | Low | fixed: `Zeroizing<String>`, redacted `Debug` |
| No length check or uniqueness on name, login and slot | Low | fixed: CHECK and UNIQUE constraints |
| The API role could delete rows | Low | fixed: `SELECT, INSERT, UPDATE` only (a revoked row is kept) |
| Hash and key sizes not enforced | Low | fixed: `octet_length = 32` checks |
| ADR-015 cited twice in module layout | Low | fixed |

Added after the cumulative review of batches 158-160 (finding 1): 04's `KeyringTransfer` port and its contract document.

Public repository: added lines scanned for IPv4 addresses, token prefixes and private keys: none.
