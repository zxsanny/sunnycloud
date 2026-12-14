# Cumulative Review — batches 207 to 227 (loop 1)

**Date**: 2026-12-13
**Range**: `eecaf9a..0a6aef2` (59 commits; iPhone app and its shared code, Android, desktop on macOS, licence notices, web)
**Verdict**: PASS_WITH_WARNINGS since 2026-12-13 (was FAIL: F1 and F2 were Critical and waited for the owner; both are fixed as they chose, D43 A and D44 A; every other finding is fixed, recorded or waits for a decision)

Three read-only reviewers split the change (iOS; shared mobile and Android; desktop, scripts and web). The findings below are the merged list. "Checked" says whether this session re-read the code behind it.

## Findings

| # | Sev | Category | Location | Finding | Checked | Outcome |
|---|---|---|---|---|---|---|
| F1 | Critical | Bug | `PhotoKitLibrary.swift:92`, `pipeline.rs:176` | iOS: one failed export ends an original as `failed` for good | yes | fixed (D43 A): a lost network or a full phone waits, other failures are retried at app open, at most 3 times; error codes not seen on a device |
| F2 | Critical | Spec-Gap | `PhotoKitLibrary.swift:111` | iOS: burst frames and hidden photos are not listed, and the status says all is uploaded | yes (PhotoKit default not run on a phone) | fixed (D44 A): all burst frames and hidden photos are fetched; iOS still withholds hidden ones while the Hidden album is locked (said in Settings) |
| F3 | High | Bug | `BackupRunner.swift`, `IPhoneBackup.swift` | iOS: "Wi-Fi only", "only while charging" and the iCloud rule were asked only when a run started | yes | fixed: a change of network or charger cancels a run no longer allowed and re-asks the download rule |
| F4 | High | Bug | `checkpoint/asset_repo.rs` `unknown_ids` | A waiting Live Photo video or edited version that ended `skipped_gone` never came back | yes, failing test | fixed; contract row updated |
| F5 | High | Bug | `settings/src/app/start.rs` | macOS: "Start sunnycloud" ran `systemctl` | yes | fixed: opens the bundle |
| F6 | High | Bug | `scripts/ci/macos-app.sh` | macOS: signing the bundle failed with the licence file in `Contents/MacOS` | yes, reproduced with `codesign` on the Mac | fixed: `Contents/Resources` |
| F7 | High | Spec-Gap | `daemon/src/tray/view.rs` | macOS: the tray did not show the AC-67 text and counted a refused folder as a hold | yes, failing test | fixed; the rule is now shared with the window (`ipc_schema`) |
| F8 | Medium | Bug | `BackupRunner.swift` | iOS: a request made while a run was starting was dropped | yes, failing test | fixed |
| F9 | Medium | Bug | `PhotoAssetSource.swift` | iOS: a secondary resource of a newly visible photo could be reported gone | yes, failing test | fixed |
| F10 | Medium | Security | `KeychainSessionStore.swift` | iOS: the sign-in survives deleting the app | yes | fixed (D45 A): a new install removes the earlier install's Keychain item |
| F11 | Medium | Bug | `PhotoKitLibrary.swift:87` | iOS: an export or iCloud download cannot be cancelled, so an expired background window returns late (AZ-3979 AC-2) | yes | open: no test can show it without a phone; follow-up below |
| F12 | Medium | Performance | `pipeline.rs:93` | iOS: up to 9 originals are exported before the first upload, so a 30 s window may upload nothing (AC-52) | suspected, not measured | open: needs a phone (N16) |
| F13 | Low | Security | `unix/mac_trash.rs:70` | macOS: the Trash folder of a shared volume can be swapped between check and rename | no | fixed (D46 A): the folder is held open and the rename goes through it |
| F14 | Low | Spec-Gap | `local_changes/rules.rs:10` | `.DS_Store` is synced; no document names it | no | fixed (D46 A): excluded by default, and it does not keep a deleted folder |
| F15 | Low | Bug | `settings/src/app/log.rs` | macOS: the window logged to another folder than the daemon | yes | fixed; no test (infrastructure) |
| F16 | Low | Bug | `PhotoSource.kt:74`, `backup_screen.dart:382` | Android: removing an album shows its waiting photos as "Gone before upload" | no | open: no document says what to show |
| F17 | Low | Spec-Gap | `backup_screen.dart:251` | iOS: progress counts files, the limited-access banner counts photos (AZ-3980 AC-1) | no | open: needs a new status field |

## Cross-batch checks

| Check | Result |
|---|---|
| The same rule in two places | One found: the refused-folder filter was in the window only (F7), now in `ipc_schema` |
| Android after the shared code changed for iOS | No regression found |
| Linux after `platform_fs/linux` became `platform_fs/unix` | Two harmless changes (temp names from a UUID, a missing trash home is made) |
| Windows | No `cfg` gate found that would break the build; not compiled (no Windows job in CI) |

## Verification of the fixes

- Linux: `mobile_backup` tests (131), daemon library tests (360, 1 ignored), settings tests; `clippy -D warnings` on the changed crates.
- macOS: the signing case before and after, on a throwaway bundle.
- iPhone simulator: the two new tests of F8 and F9 failed before the fix; after it the whole package ran 32 tests, all passed, 1 skipped by design (the real Keychain).
- macOS: `clippy -D warnings` on the daemon and the window (found one more error of this fix, an unused variable, corrected), the window's tests.
- The lint passes of CI without its two database steps. The format check found two long lines of AZ-3920 that had failed CI; fixed here.
- Not run: the settings window's Start button on a Mac, anything on a real iPhone.

## Carried forward

- F11: use `PHAssetResourceManager.requestData`, whose request id can be cancelled.
- F12: measure on a phone, then limit the export window by bytes on iOS.
- The reviewers did not read: generated bindings, licence text, the Swift sign-in and status channel files, the web tests.
