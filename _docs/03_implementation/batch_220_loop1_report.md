# Batch Report

**Batch**: 220
**Tasks**: AZ-3982_ios_reinstall_rebuild
**Date**: 2026-12-13
**Tracker**: AZ-3982 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3982_ios_reinstall_rebuild | Done, device checks not run | `tests/run_backup/ios_resources.rs` | the 3 iOS resource tests of the shared crate pass | no iPhone code: the rebuild is inside `run_backup`, which the PhotoKit source and `BackupRunner` already feed |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 0 media bytes after reinstall | Pass over a fake source with PhotoKit's shapes; proxy log on a phone NOT-RUN(H-IOS) | `a_reinstalled_iphone_links_every_resource_of_a_photo_and_sends_nothing` |
| AC-2 listing first, lookups as fallback | As built in AZ-3998: the listing is read first and every asset's content is hashed against it; `lookup_revisions` asks only about a file from an older listing | `reinstall.rs` |
| AC-3 collision suffix kept | Pass (two originals named `IMG_0001.HEIC`; names covered in `reinstall.rs`) | same test |

AC-2's wording ("only assets it cannot match are hashed") differs from the shared behaviour: asset ids change when
the phone rebuilds its library, so content decides. Not checked on a phone: that PhotoKit exports the same bytes for
a resource after a reinstall. An edited render that PhotoKit re-encodes would upload once more.
