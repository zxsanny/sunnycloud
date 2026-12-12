# Design decisions: AZ-3999, the screens of the phone app

## D35: which albums are backed up before the user chose any

**Label**: needs attention. Photos of an album that is not backed up are gone with the phone, and the user may not notice.
**Came up in**: AZ-3999, flagged concern "The albums backed up before the user chose any"
**Decision**: Today every album is backed up (`SettingsStore.kt:8`, `buckets` null). The approved drawing of the settings shows
"Camera, Screenshots". The backup starts right after the sign-in, before the user can open the settings
(`BackupApplication.kt`, `signIn` and `opened`).

**Evidence**: the album filter is one condition of every MediaStore query (`PhotoSource.kt`, `arguments`), so it also applies to
photos the user picked by hand under limited access (AC-53). An album added later is found with its older photos
(`discovery.rs:32-36,61-74`); one taken away leaves its files on the server, in one flat folder without the album name
(`pipeline.rs:308-312`).
**Not verified**: the defaults of Immich and Nextcloud.

| | A: all albums | B: Camera and Screenshots, and the Backup screen says what is left out | C: ask before the first backup |
|---|---|---|---|
| Reversible | costly: uploaded pictures are removed by hand | yes, while the photos are still on the phone | yes |
| If it is wrong | messenger pictures and memes fill the storage | photos of other albums are lost with the phone when the user ignores the card | nothing is backed up while the question is open |
| Standard | less common | like Google Photos | like Ente |
| Critical resource | none named | none named | none named |
| Automation | by itself | by itself; one tap to add albums | one answer needed before anything starts |

**Simplest alternative**: B without the card. Lost: it leaves photos out without a word.

**Part of B**: camera photos are recognised by their folder (`DCIM/`), because makers name the album differently; photos picked by
hand under limited access are always backed up; "all albums" gets a value of its own, apart from "never chosen"; a new command
lists the albums with their number of photos.

**Recommendation**: B. It can be widened later without loss, and the user sees what is left out.
**Second opinion**: agrees (the same default, the same card).
**Outcome**: B, chosen by the owner 2026-12-12

## D36: values of the approved drawings that nothing sends yet

**Label**: safe to accept unread. Applied 2026-12-11.
**What**: the time of the last backup, the account name and the storage used and total are added as optional fields; the estimate
of the time left is left out.
**Why it is safe**: reversible (`backup_core.md`: a new optional field does not break consumers); nothing is lost if it is wrong,
the values are only shown; standard: one existing read, `GET /api/v1/accounts/me` (`account/wire.rs`, `account`), which a phone's
session may call; no critical resource is named. The three are in the drawings the owner approved. The time left has no source and
would be a guess that jumps with the network and the size of videos.
**Rules**: "Last backup" is the end of the last completed run, also when there was nothing new. The storage numbers are shown only
when the account's own quota is full: a nearly full server disk pauses with the same reason (`verdict.rs`, `FreeSpaceFloor`).
**Undo**: remove the fields and their lines on the screens.
