# Cumulative Review: batches 237 to 239 (loop 2)

**Date**: 2026-12-17
**Range**: after `1eea79f` up to the commit of batch 239: the test with two devices on the real server, the vault library of the
phone, the web page
**Verdict**: PASS

## Checks

| Check | Result |
|-------|--------|
| File length, 500 lines | All below; the longest are `lib/transfer/engine.ts` (488), `sync-core/src/client.rs` (480) and `mobile_backup/src/backup_core.rs` (471). Generated code and lockfiles are exempt |
| Swallowed errors in added lines | none outside generated code and tests |
| Layering | `scripts/ci/layering.py`: the 20 rules hold. `vault-core` is in the browser module and in the v1.2 library of the phone, and in no release of v1.0 or v1.1 and not in the server |
| The same number in two places | The longest name in a vault (104 bytes) is in `vault-core` only; browser and phone ask the core. The largest file comes from the server when a vault is opened |

## Read across the batches

- **The browser and the phone behave the same** where both lost something once: after a broken connection during the creation both
  ask the server whether the vault was made; both refuse a vault that is not the one they opened before; both save nothing of a
  file that was changed. Each has a test for it.
- **The recovery key** is the one thing that cannot be given again. Both clients had a way to lose it, found in the reviews of
  batches 238 and 239, and both are closed. Making a new one is a backlog item.
- **One sender per app**: the web page uses the transfer service, the phone the transfers of `sync-core`.

## Carried forward

- The external review (AT-19-2) is not booked (`OPERATOR_TODO.md` N20). v1.2 cannot ship without it.
- The secret scan is red because of the published test keys in the vectors: the exemption is asked from the owner.
- The Swift bindings and Safari have never run (`NOT-RUN(H-MAC)`).
