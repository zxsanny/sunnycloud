# Product Implementation Completeness Gate, loop 2 (the vault)

**Date**: 2026-12-17. Method: the specs of the 14 tasks of batches 234 to 241 against the code, the tests and the batch reports, and a
search for stand-ins (`todo`, `stub`, `fake`, `mock`, `placeholder`) in the vault's sources, which found none.

## Result: PASS, with checks that need somebody or something else

| Task | Class | Open |
|------|-------|------|
| AZ-4659 encrypted names; AZ-4662 the server refuses readable entries; AZ-4015 vectors; AZ-4016 damaged inputs | PASS | AZ-4015 AC-4: the Swift run needs a Mac |
| AZ-4013 the core in the browser; AZ-4014 the core on the phones | PASS | Safari and Swift: a Mac |
| AZ-4017 time and memory | PASS | The time on the server's own processor |
| AZ-4018 package for the reviewer; AZ-3928 two devices | BLOCKED | The outside review (N20). v1.2 is not released before it |
| AZ-4025, AZ-4026 the phone's library | PASS | The time to open on a low-end phone (N17, N18) |
| AZ-3954 the web page | PASS | Memory with a 100 MiB file on an iPhone and on a 4 GB Android phone |
| AZ-4027 the phone's screens | PASS, one check not met | AC-5 asked for no copy of the typed passphrase and of the recovery key in memory after the lock. The key is gone, the two texts are not: question 7 for the reviewer |
| AZ-3675 the whole way | PASS | Safari: a Mac |

Not in this loop, as tasks or ideas: the vault on the iPhone, a new recovery key for a vault, the vault among the ordinary files of the
Files page (`_docs/02_tasks/backlog/`).

## System Pipeline Audit

| Pipeline | State | Evidence |
|----------|-------|----------|
| F17 on the web: page, Worker with the vault core, transfer service, vault routes, vault service, database and file store | WIRED | `vault-pipeline.spec.ts` in Chromium and Firefox on the release build; callers in `batch_241_loop2_report.md` |
| F17 on Android: screen, channel, phone library, vault core, the same routes | WIRED | `tests/consumer/android/test_vault.py` on an emulator; `vault_phone` |
| A vault entry and the workers, shares and the desktop's sync | WIRED as a refusal | No job, no share (`vault-pipeline.spec.ts`), no encrypted name in the sync (`local_changes/rules.rs`) |
| The vault in v1.0 and v1.1 | Absent, as intended | Checks of the web build and of the Android app without the vault |
