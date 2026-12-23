---
loop: 23
branch: dev
---
# Download a whole vault as one zip

**Task**: AZ-4759_vault_download_all
**Name**: Download a whole vault as one zip
**Description**: "Download all" saves every file of the open vault as one zip; a panel at the bottom right shows the progress.
**Complexity**: 5 points
**Dependencies**: AZ-4713, AZ-4754
**Component**: 16 web_app
**Tracker**: AZ-4759
**Epic**: AZ-4473

## Problem
A vault gives its files back one by one only (owner, 2026-12-23: "add button Download all in the vault - which auto zip all the contents and downloads it", with a panel at the bottom right as in Google Drive and "horizontal progress bar like zipping … and then downloading").

## Acceptance Criteria
**AC-1**: "Download all" saves `<vault name>.zip` with every folder, empty ones too, and every file of the vault, whichever folder is open. Another program opens it.
**AC-2**: It works for everybody who can open the vault, also with a share that only allows viewing.
**AC-3**: A panel at the bottom right shows two bars, "Downloading" in bytes and "Zipping" in files, then "Saved". Files being added and single downloads stand in the same panel.
**AC-4**: A file that is damaged, has vanished, is held by a computer that is offline, or has an unreadable name is left out and named at the end with its reason. A connection that stays lost, or a place that cannot be written, ends the download and nothing is saved.
**AC-5**: It can be cancelled at any time. Locking or leaving the vault ends it, and the locked page says so. Closing the page while it runs asks first.
**AC-6**: Names cannot lead out of the folder the zip is unpacked into, and two names that differ by case only both survive.

## Decision
The server cannot read a vault, so the browser downloads and decrypts the files first and then zips them: "Downloading" comes before "Zipping", and both bars move together, four files at a time. A file goes into the zip only after all of it was checked. The zip is written by a small writer of our own with no compression: photos, videos and office files do not get smaller. Plain text goes only into the file the person chose, never into the private files of the browser.

A browser without a save dialog (Firefox, Safari) holds the whole zip in memory until it is saved, so a very large vault can fail there.

## Out of scope
A part of a vault or a chosen folder, going on with a cut-off download, compression.
