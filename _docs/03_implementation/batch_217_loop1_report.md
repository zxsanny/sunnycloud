# Batch Report

**Batch**: 217
**Tasks**: AZ-3976_ios_photokit_asset_source
**Date**: 2026-12-12
**Tracker**: AZ-3976 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3976_ios_photokit_asset_source | Done, device checks not run | `src/mobile/ios/MobileBackup/Sources/BackupHost/` (`PhotoAssetSource`, `PhotoLibrary`, `PhotoKeys`, `ExportedFile`, `PhotoKitLibrary`), its tests, `backup_core.md`, 18 section 4 | `ios-test.sh` on the owner Mac: 15 tests, 14 pass, 1 skipped (Keychain) | `PhotoKitLibrary` has only been compiled and linked, never run against a photo library |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 new assets after a token | Pass over a fake library; PhotoKit NOT-RUN(H-IOS) | `PhotoAssetSourceTests` |
| AC-2 edited photo is linked resources | Pass (source side); server side in AZ-4019 | four resources of an edited Live Photo, one group |
| AC-3 limited access | Pass over a fake library; NOT-RUN(H-IOS) | |
| AC-4 picked photos back up next run | Source side pass; 30 server files NOT-RUN(H-IOS) | a new id answers with every resource |
| AC-5 access level | Pass (mapping) | each authorization status |
| AC-6 reading a resource | Pass over a fake library; NOT-RUN(H-IOS) | bytes, `NeedsDownload`; the export never allows network access |

Choices made here (in `backup_core.md`): `size` is 0 before the export (PhotoKit has no public size, the core uses the
opened file); visible ids and count are per photo, not per file; hidden photos and shared albums are not listed
(PhotoKit's default); roles `video` and `alternate_photo` added to the four of D40.
