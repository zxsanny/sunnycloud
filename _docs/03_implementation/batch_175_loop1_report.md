# Batch Report

**Batch**: 175
**Tasks**: AZ-3893_platform_fs_windows
**Date**: 2026-12-10
**Tracker**: AZ-3893 → In Testing (read back after the commit)
**Last cumulative review**: batches 171-173

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3893_platform_fs_windows | Done, AC-4 partly NOT-RUN | `platform_fs/windows/{mod,nt,classify,source,recycle,trash}.rs`, trait doc, `Cargo.toml` | 17 new on Windows | None |

All Windows results are from WIN-LAP (Windows 11 build 26300, NTFS, administrator token over ssh).

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass | 10,000 junction swaps in 505 s: 20,428 writes landed, 114,023 refused as `EscapesRoot`, 0 files outside |
| AC-2 | Pass | 10 names refused as `NameNotRepresentable`, nothing created |
| AC-3 | Pass | Content and original path read back from `$Recycle.Bin`; `TrashUnavailable` with the file kept on a share, with the bin turned off and for an 8 MB file against a 1 MB bin |
| AC-4 | Classification pass; DS-14 leg NOT-RUN | The cfapi test provider (E-31/c22) does not exist yet |
| AC-5 | Pass | Exclusive lock gives `Locked` for read, replace and trash |
| AC-6 | Pass | Ids survive renames, kinds, hard links, probe. The symlink kind is covered by the tag classification, the junction on disk |
| AC-7 | Pass | 1,505 entries equal `stat_no_follow`; a file locked against every open is listed |

Run by hand, `#[ignore]` in the normal run: the two `C$` share tests (administrator) and the oversized-file test (small recycle bin). CI has no Windows runner.

Differences from the spec: the runs had an administrator token, not a standard user. The junction test stands for symlinks, which need a privilege to create.

## Found by running on real Windows

| Finding | Fix |
|---|---|
| The shell permanently deletes a file larger than the recycle bin after announcing a recycle | The file gets a second name first and is put back (`TrashUnavailable`) |
| Backup intent let an administrator token read an exclusively held file | No open uses it except the `CreateFileW` of the root, which needs it |
| A network share refuses the POSIX rename and delete requests | Fallback to the older requests |
| Three `update-sign` tests failed on Windows, where the tool refuses every key file by design | Moved to the Unix-only `updater/tests/sign_files.rs` |

## Code Review Verdict: PASS_WITH_WARNINGS

Reviewed inline. One finding fixed: `open_for_read` accepted sockets and other special kinds. Open and recorded in 14 §15: exFAT roots are refused at `open_root` (risk 6); a crash within milliseconds of an oversized file's destruction leaves its only copy under the temp prefix (risk 7, constraint on AZ-3905).

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `audit.sh`, `rust-lint.sh`, `check-coverage.sh`, the `vault`, `test-clock` and `test_hold` legs. After them only the signing tests moved to their own file; the daemon's fmt, clippy and tests ran again. Windows: daemon clippy clean, whole daemon suite green (68 unit, 13 file-layer), then the swap and small-bin runs.

## Discovered during implementation

| Finding | Spec ref | Proposed handling | Clear? |
|---|---|---|---|
| Folder deletes must go file by file on Windows; the stale-temp cleanup must spare an only copy | AZ-3905 | constraints added there | clear |
| CI `supply-chain` was red since the push of `3826c5a`: serde_json 1.0.154 (RUSTSEC-2026-0649, -0650, -0659), four yanked crates | none | bumped in a commit of its own | clear |

## Commit

`[AZ-3893] Windows file layer: handle-relative writes, recycle bin`

## Next Batch: AZ-3894 (watcher, scanner); the Windows spikes AZ-3883, AZ-3884, AZ-3886; cumulative review after batch 176
