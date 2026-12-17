# Code Review Report
**Batch**: AZ-4027_mobile_vault_screen | **Date**: 2026-12-17 | **Verdict**: PASS

## Findings

None open. Found and fixed before this report:

| # | Severity | Category | File | Title |
|---|----------|----------|------|-------|
| 1 | Medium | Bug | `src/mobile/lib/src/ui/vault/vault_screen.dart`, `vault_parts.dart` | On the locked page a screen reader read the heading and the note as a part of the passphrase field. Each has its own place now |
| 2 | Medium | Bug | `src/mobile/android/app/src/vault/kotlin/org/sunnycloud/backup/Documents.kt` | A file of another app was opened on the main thread, which can take as long as a download. It is opened with the first read, away from it |
| 3 | Low | Bug | the same file | Another app that fails while it is asked for the name of a file would have ended ours |

## Checked

- **Secrets**: a passphrase and a recovery key cross once, as the argument or the answer of their own command. They are in no event,
  no error and no log. While the recovery key is shown Android makes no picture of the screen: the picture of the emulator is black.
- **The lock**: it wipes the key in the library first and then empties the screen; an answer that comes later is thrown away. Closing
  the screen, five minutes away from the app and a sign-out all end there.
- **Nothing is called saved before it was checked**: a target that was not written to its verified end is deleted.
- **One uploader**: the camera backup has no way into the vault, and the check for a second uploader passes.
- **Nothing ships early**: the build without the vault was made and looked into.
