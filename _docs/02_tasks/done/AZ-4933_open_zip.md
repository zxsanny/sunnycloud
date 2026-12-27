---
loop: 46
branch: loop/46-zip-dragdrop-mts
---
# Open a zip and take files out of it

**Task**: AZ-4933_open_zip
**Name**: Open a zip and take files out of it
**Description**: A zip opens as a list of what is in it; all of it or chosen files and folders can be extracted, also from a zip with a password.
**Complexity**: 5 points
**Dependencies**: AZ-4762
**Component**: 16 web_app
**Tracker**: AZ-4933
**Epic**: none

## Problem
A zip in the cloud could only be downloaded as it is (owner, 2026-12-27: "make zip workable - user should be able to open it, extract it, extract some file out of it").

## Acceptance Criteria
**AC-1**: Opening a `.zip` shows its folders and files with their sizes, without downloading all of it. Also in a folder that is shared with the person, who may only view it.
**AC-2**: "Extract all" puts everything into a new folder beside the zip; a taken name gets a number.
**AC-3**: Chosen files and folders can be extracted alone. One file goes beside the zip, and can also be saved to the computer.
**AC-4**: A protected zip (AES, or the old ZipCrypto) asks for its password; a wrong one is said and can be typed again.
**AC-5**: No name in a zip leads out of the folder, no two files get one path, and a zip that is damaged or lies about its sizes gives no file at all.
**AC-6**: What was unpacked does not stay in the browser: it is removed when the upload has ended and nothing is left to try again, ten minutes after a download, or at the first visit after a day when the tab was closed.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: archives of strangers are parsed in the browser; a new dependency; decrypted files on the disk of the browser | security audit of this loop | open | High |

## Out of scope
Other archive formats (rar, 7z, tar), a preview of a file inside the zip, zips in a vault, the phone and desktop apps.
