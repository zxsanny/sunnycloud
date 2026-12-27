---
loop: 46
branch: loop/46-zip-dragdrop-mts
---
# Make a zip, add to one, protect it with a password

**Task**: AZ-4934_make_zip
**Name**: Make a zip, add to one, protect it with a password
**Description**: The menu of files and folders puts them into a new zip, with a password when wanted, or into a zip that is in the folder.
**Complexity**: 5 points
**Dependencies**: AZ-4933
**Component**: 16 web_app
**Tracker**: AZ-4934
**Epic**: none

## Problem
Files could be put into a zip only by downloading them (owner, 2026-12-27: "also zip files (in the context menu), or add to existing zip. Also add password encryption support").

## Acceptance Criteria
**AC-1**: "Zip…" in the menu of one or several files and folders makes a zip of them in the open folder.
**AC-2**: "Add to a zip…" puts them into a zip of the open folder. Nothing in it is replaced: a taken name gets a number. The zip before stays in its version history.
**AC-3**: With a password every file is encrypted with AES-256 (WinZip AE-2); other programs open it. The old ZipCrypto is never written.
**AC-4**: The password has at least 12 characters, is typed twice, and has only characters that every program reads the same. It is not stored, logged or sent.
**AC-5**: The dialog says that a forgotten password is lost, that file names stay visible, and that the zip window of Windows cannot open it.
**AC-6**: A protected zip takes more files only with its password, and they are protected with it too.
**AC-7**: When one file cannot be read there is no zip, and the file is named. Vaults are refused.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: password encryption of people's files | security audit of this loop; owner decision D3 | open | High |

## Out of scope
Deleting the originals, deleting or renaming inside a zip, changing or removing its password, hidden file names, zips of another folder.
