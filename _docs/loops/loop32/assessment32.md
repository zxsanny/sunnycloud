# Feature assessment — loop 32

loop: 32
feature: phone-list-of-vaults
rounds: 1
verdict: COMPLETE for the Android app, the walk on the virtual phone (E) still to run
report_of_round: 1

## Round 1

**Date**: 2026-12-23

Tests: C = `src/mobile_vault/src/tests/`, S = `src/sync-core/tests/request_retry.rs`, P = `src/server/tests/vault_phone/` (two people, the real
server), K = `VaultChannelTest.kt`, W = `src/mobile/test/vault_test.dart`, E = `tests/consumer/android/test_vault.py` (virtual phone, real server).

| id | scenario | status | evidence |
|----|----------|--------|----------|
| AZ-4783 AC-1 | Own vaults, oldest first, then the shared one with its owner and role | covered | C, P |
| AZ-4783 AC-2 | A second vault, each with its own passphrase | covered | C, P, E |
| AZ-4783 AC-3 | The oldest is erased, the next opens without an alarm | covered | C |
| AZ-4783 AC-4 | A swapped or older header, also under a new id, is refused | covered | C |
| AZ-4783 AC-5 | The record of the time with one vault is found and moves | covered | C |
| AZ-4783 AC-6 | A shared vault with edit rights is used through its share | covered | C, S, P |
| AZ-4783 AC-7 | A vault that may only be viewed is never changed | covered | C, P |
| AZ-4784 AC-1 | The list, with owner and rights; the page as before without a vault | covered | W, E |
| AZ-4784 AC-2 | Choosing a vault, and back to the list | covered | W, K, E |
| AZ-4784 AC-3 | A name for a further vault; a name in use is refused | covered | W, P, E |
| AZ-4784 AC-4 | No Add a file, Rename or Delete in a vault to view | covered | W |
| AZ-4784 AC-5 | A vault in the Trash says so and does not open | covered | W |
| AZ-4784 AC-6 | A lock shows the page of that vault and no name of a file | covered | W |

## Looked at beyond the criteria

- A chosen vault that was erased, or is no longer shared, leads back to the list, which says so (W).
- A vault that opens, or is refused, after the person went back to the list leaves the list as it is (W).

## Independent review

One read-only agent (Opus) read the change: 1 High (the new test for the virtual phone read a field the server does not send), 6 Medium and
3 Low. All fixed, with a test for each fault in the code; the five about security are in `security_report_loop32_phone_list_of_vaults.md`.

## What stays as it is

- Sharing, restoring from the Trash and leaving a share are on the web page only (spec, Not here).
- The iPhone app has no vault yet (`ios-vault.md`, waits on D57 and a Mac).
