# Design decisions: iPhone findings of the review of batches 207 to 227

## Asked

### D43: an iPhone photo whose export fails once is never backed up

**Needs attention because**: a wrong choice loses photos from the backup without a word, and two of the fixes change what the shared core and its contract promise, for Android too.
**Came up in**: cumulative review of batches 207-227, finding F1 (Critical).
**Decision**: every PhotoKit export error except "network access required" becomes `OpenError::Failed`; the core marks the asset `failed`, which is final until its change token moves. An original's token never moves, so a lost connection during an iCloud download or a full phone ends the photo for good.

**Evidence**: `PhotoKitLibrary.swift:92-94`, `PhotoAssetSource.swift:130-133` and `:149-160` (originals have no stamp), `backup/pipeline.rs:176-179`, `checkpoint/asset_repo.rs` (`store_listed` resets only on a moved token, `store_unknown` only `skipped_gone`), `backup_core.md:67` and `:98`; the contract rejects the same reasoning for `SourceChanged` at `backup_core.md:66`. Screen: `lib/src/ui/backup_screen.dart` counts it under "failed".
**Not verified**: which PhotoKit error codes a dropped network and a full disk give (no iPhone, N16).

| | A: keep what can pass waiting, retry the rest | B: host change only |
|---|---|---|
| What happens | A network failure during an iCloud download leaves the photo waiting as "only in iCloud". No free space leaves it waiting with its own line on screen. Any other failure stays `failed`, and is tried again when the app is opened, at most 3 times | A network failure during an iCloud download leaves the photo waiting. A full phone and every other error still end it for good |
| Reversible | yes: checkpoint state; the new column and status field are additive | yes |
| If it is wrong | a broken original is read up to 3 more times | data loss: photos silently stay out of the backup |
| Standard | extends the `NeedsDownload` and `SourceChanged` rules of the contract | the existing `NeedsDownload` rule |
| Automation | by itself | manual: only a reinstall retries |

**Simplest alternative**: B. It lost because a full phone during a first backup can end many photos.

**Recommendation**: A, decided by the only one that loses no photo.
**Second opinion**: A (an independent agent that saw the problem, not this session's options): agrees; it added the free-space reason on screen and the limit of 3.
**Outcome**: A (owner, 2026-12-13). Built: `OpenError::NoSpace`, `AssetStore::retry_failed` at `AppOpen` (3 retries), `PhotoKitLibrary.exportFailure`, `needs_space` on screen.
**Flagged**: no

### D44: which iPhone photos are backed up: burst frames and hidden photos

**Needs attention because**: including hidden photos shows them unhidden in the web gallery and on synced computers, which cannot be undone once copies have spread; leaving them out leaves them without a backup.
**Came up in**: the same review, finding F2 (Critical).
**Decision**: the fetch filters by media type only, so PhotoKit's defaults apply: of a burst only the representative and picked frames are listed, hidden photos are not listed, and the status says everything is uploaded. Android backs up every frame, since each is its own file.

**Evidence**: `PhotoKitLibrary.swift:47-55`, `:111-122`; `03_implementation/batch_217_loop1_report.md:24-25` records "hidden photos and shared albums are not listed" as PhotoKit's default, and no contract row holds it; `00_problem/problem.md:3` and `:7`; `PhotoSource.kt:121-150`.
**Not verified**: PhotoKit's defaults and whether the change-history path (`PhotoKitLibrary.swift:28-45`) lists hidden or burst items that the full listing leaves out (no iPhone, N16).

| | A: all burst frames and hidden photos | B: all burst frames, not hidden ones | C: leave both as today, say so on screen |
|---|---|---|---|
| Reversible | costly: copies of hidden photos stay on the server and synced computers | yes | yes |
| If it is wrong | leak: hidden photos visible to whoever sees the library | data loss: hidden photos have no backup | data loss: burst frames and hidden photos have no backup |
| Standard | as Android (every file) | PhotoKit option `includeAllBurstAssets` | PhotoKit's default |
| Automation | by itself | by itself | by itself |

**Simplest alternative**: C. It lost because people who delete photos after a backup lose them.

**Recommendation**: A, decided by no data loss; B if hidden photos should never leave the phone.
**Second opinion**: all burst frames: agrees. Hidden photos: leans to include, and says this one is the owner's call. Shared albums stay out.
**Outcome**: A (owner, 2026-12-13). Built: `includeHiddenAssets` and `includeAllBurstAssets` on every fetch. Found while building: iOS does not return hidden assets while the Hidden album is locked, which is its default since iOS 16 (Apple, `PHAsset.isHidden`), so hidden photos are backed up only when the user turns that lock off; the Settings screen says so.
**Flagged**: `revisit-security`: hidden photos leave the phone once the lock is off.

### D45: the sign-in that stays on an iPhone after the app is deleted

**Needs attention because**: it is about sign-in, and the wrong choice puts one person's photos into another person's account.
**Came up in**: the same review, finding F7 (Medium, security).
**Decision**: the session is a Keychain item that nothing removes on uninstall; iOS keeps such items (platform behaviour). A reinstall comes up signed in, with an empty checkpoint, and goes on backing up.

**Evidence**: `KeychainSessionStore.swift:62-69`, `:126-135` (cleared only on sign-out or a rejected token); `IPhoneBackup.swift:27-34` (checkpoint and log go with the app); `backup_core.md:127-131` (a reinstall uploads 0 media bytes either way); `18_ios_app/description.md:79` (AC-46 asks only for that); Android loses its token with the app (`restrictions.md:28`).
**Not verified**: that the current iOS still keeps Keychain items across uninstall (no iPhone, N16).

| | A: a new install starts signed out | B: as today |
|---|---|---|
| Reversible | yes: a few lines, no data | yes, but photos already uploaded cannot be taken back |
| If it is wrong | one sign-in more after a reinstall | leak: a next owner of a phone that was not erased backs up into the previous account |
| Standard | an install marker in the app's own folder, as many iOS apps do | platform default |
| Automation | by itself | by itself |

**Simplest alternative**: B. It lost because the next user of the phone cannot see whose account receives their photos until they look.

**Recommendation**: A, decided by the only one that does not leak.
**Second opinion**: A: agrees (and says it follows from RESTRICT-33 and Android parity).
**Outcome**: A (owner, 2026-12-13). Built: `KeychainSessionStore(installMarker:)` removes an earlier install's item before any read or write. The server still lists the earlier session until it ends there.
**Flagged**: `revisit-security`

### D46: two small Mac fixes (Trash on a shared volume, `.DS_Store`)

**Outcome**: A (owner, 2026-12-14). Built as F13 and F14 of the review. Added while building, not part of the question: excluding `.DS_Store` alone would have made every folder deleted on the server stay on a Mac and go back up, so a folder that holds only those files is trashed with them (they go to the Trash, nothing is unlinked). A user rule `!.DS_Store` syncs them again.
