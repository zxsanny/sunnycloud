# Batch Report

**Batch**: 227
**Tasks**: AZ-3912_access_denied_message
**Date**: 2026-12-13
**Tracker**: AZ-3912 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3912_access_denied_message | Done | the window's `model/attention.rs`, `app/view.rs`, `attention.slint`, `status.slint`; 15 `tests.md` IT-15-14 | window lib 76 passed, clippy clean (Linux) | screen not looked at |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 message within 10 s | Pass for what is shown | the unit test: a refused pair is shown once and not as "folder missing"; the rows are built from each status as it arrives |
| AC-2 message clears | Pass | the rows come from the status alone |
| AC-3 none on Linux and Windows | Pass | the daemon's list is empty there |

Also shown in the Folders tab as "Access denied" in place of "Folder missing". Not run: the window on a screen with a
refused folder.
