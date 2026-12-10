# Batch Report

**Batch**: 178
**Tasks**: AZ-3902_directory_move_case_roots
**Date**: 2026-12-10
**Tracker**: AZ-3902 → In Testing (read back after the commit)
**Last cumulative review**: batches 174-176; next after batch 179

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3902_directory_move_case_roots | Done; server legs NOT-RUN | `src/desktop/daemon/src/pair_worker/**` (new `moves.rs`), `local_index` (`move_entry`, `remove_entry` instead of `replace_entry`), `local_changes/front.rs`, `platform_fs/fake.rs` | 16 new | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass | 2,000 files: one `move_node`, no upload, no delete, the same node. Also on the real disk (Linux, NTFS) |
| AC-2 | Pass | All ids lost, 2,000 files: one `move_node` after comparing size, time and hash |
| AC-3 | Pass | One file with other bytes: created anew, 2,000 deletes hold the pair, nothing deleted on the server |
| AC-4 | Pass; ext4 casefold NOT-RUN | One `move_node`, one entry, for files and folders, in either order of the two hints. On NTFS against the real file system |
| AC-5 | Pass | Both files are sent, the second becomes the conflict copy; a later edit of it reaches its own node |

The server is the in-memory one with the rules of the real one. The case-only rename is covered on the real server by its own tests (`02_tree/tests/tree/mutation_moves.rs`). IT-14-7 against the server container: NOT-RUN. ext4 casefold needs a formatted volume (root): NOT-RUN.

## Differences from the spec

- **The id of a folder alone is not enough.** Linux gives the id of a deleted folder to the next new one, and that folder must not get the old node with its share links. At least one known file has to be at its place in it (same id, size and time); an empty folder needs its indexed time. Without that it is a new folder, and its files are still moved one by one.
- **The comparison of contents is used only where the files lost their ids too.** Someone who makes a new folder, moves every file of a shared one into it and removes the old one has a new folder. The cost on a disk that keeps the ids of files but not of folders: one move per file instead of one for the folder.

## Discovered during implementation

| What | Spec ref | Handling | Clear? |
|------|----------|----------|--------|
| On a case-sensitive root `D` and `d` are one folder on the server | AC-5 | Its node is neither moved nor deleted while another local folder uses it; note for AZ-3905 | clear |
| On Windows a name over 255 bytes made the index lookup fail: the pass of the pair could not finish, and the hints of the same moment were lost until the next rescan | none (AZ-3894, AZ-3901) | Fixed: such a name has no entry, the others go on. That the user is told is noted in AZ-3917 | clear |
| The watcher dropped a case-only rename of a folder until the next rescan | AC-4 | Fixed | clear |
| A renamed folder was listed before its entries had moved, so every file in it would be read again | AC-1 | Listed after twice the settle time | clear |
| A hold names the old paths after its folder was renamed | AZ-3903 | Nothing wrong is deleted; counts can be too high until the next rescan. Note for AZ-3917 | clear |

## Code Review Verdict: PASS

Reviewed inline. Found and fixed before the commit: the new folder that got every file of a removed shared one took its node. Nine faults put in on purpose: eight were caught, the ninth (the worker forgets a folder that was gone in an earlier pass) showed a missing test, which is there now.

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `audit.sh`, `rust-lint.sh`, `check-coverage.sh` (3,999 tests), the `vault`, `test-clock` and `test_hold` legs. Windows: daemon clippy clean, whole daemon suite green (128 unit, 13 file-layer).

## Commit

`[AZ-3902] Folder renames as one move, case-only renames`

## Next: AZ-3905 (change applier); AZ-3904 needs it and AZ-3906
