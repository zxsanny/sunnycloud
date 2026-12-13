# Batch Report

**Batch**: 223
**Tasks**: AZ-3981_ios_icloud_optimise_opt_in
**Date**: 2026-12-13
**Tracker**: AZ-3981 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3981_ios_icloud_optimise_opt_in | Done, device checks not run | `BackupHost/ICloudDownload.swift` (new), `PhotoLibrary`, `PhotoKitLibrary`, `PhotoAssetSource`, `IPhoneBackup`, `StatusBridge`; `backup_status.dart`, `ios_parts.dart`; status channel contract; 18 section 5 | `ios-test.sh` 28 tests, 27 pass, 1 skipped (Keychain); Flutter 62 pass, analyze clean; app builds | one limit below |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 switch off downloads nothing | Pass at unit level | `ICloudDownloadTests`, `PhotoAssetSourceTests`; the shared loop keeps them pending (`ios_resources.rs`) |
| AC-2 on, Wi-Fi, charging downloads | Pass at unit level | same; a real iCloud download is NOT-RUN(H-IOS) |
| AC-3 not charging or no Wi-Fi waits | Pass | `ICloudDownloadTests` |
| AC-4 counts add up | Pass | shared core counts `needs_download` inside `pending` |

Both concerns of the spec are settled in code: the pending reason is the core's `needs_download` count, shown on the
backup screen; the rule is decided when a run starts.

Limit: a download already under way is not stopped when the charger or Wi-Fi goes, and it holds the run until it
ends. PhotoKit's export has no network limit and no cancel. If a real iPhone shows this to matter, the export would
have to move to `requestData`, which can be cancelled.
