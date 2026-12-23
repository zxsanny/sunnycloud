---
loop: 27
branch: loop/27-files-context-menu
---
# Right-click menu on the Files page

**Task**: AZ-4762_files_context_menu
**Name**: Right-click menu on the Files page
**Description**: A right click on a file or folder opens Open, Share and Download, which act on everything selected; one on the empty space makes a new document or folder.
**Complexity**: 5 points
**Dependencies**: AZ-4701, AZ-4759
**Component**: 16 web_app
**Tracker**: AZ-4762
**Epic**: none

## Problem
The Files page selects several entries, but only Move and Delete reach them. Sharing works for one entry at a time, a folder cannot be downloaded at all, and a right click shows the browser's menu (owner, 2026-12-23: "Add custom context menu with Open Share Download, and it should check also selected files and folders in order to share or download not only current item, but all selected").

## Acceptance Criteria
**AC-1**: A right click on an entry opens a menu at the pointer with Open, Share… and Download, in the list and in the grid. An entry outside the selection becomes the only selected one; a selected entry keeps the whole selection. A right click beside the entries: AC-9.
**AC-2**: The menu key and Shift+F10 open the same menu for the selection. Arrow keys, Home and End move in it; Escape, Tab, a click elsewhere, a scroll and another folder close it, and Escape gives the focus back to the list.
**AC-3**: Open does what a double click does. With several entries selected it is off.
**AC-4**: Share… on several entries opens one dialog. A person picked there gets the chosen access to every entry; who has access to only some of them is shown as such ("2 of 3 items"). Entries that the server refused are named.
**AC-5**: Download of one file is the existing download. A folder, or several entries, is one zip with the folder structure, saved without holding it in memory where the browser allows. Each file is checked against the server's hash before it counts.
**AC-6**: A file that cannot be read (gone, refused, altered, its family computer is off) is left out of the zip and named in the transfers panel, and the row does not say "Verified". A lost connection is tried again; if it stays lost, no zip is kept. A running download can be cancelled.
**AC-7**: In a folder shared with the person the menu has Open and Download, no Share….
**AC-8**: With a vault among several entries Share… and Download are off and the menu says why. A vault alone keeps Open and Share….
**AC-9**: (owner, 2026-12-23, while the loop ran) A right click on the empty space of the folder, down to the bottom of the page, opens a menu with New Text Document, New Docx Document, New Excel Document and New Folder. The selection is let go. A folder without files has the menu too.
**AC-10**: Each asks for the name in a dialog that starts with a free one ("New Docx Document.docx"); a missing ending is added. The new item is in the open folder and selected. A taken name is refused in the dialog; nothing is ever replaced. Word and Excel open the blank files without a repair.
**AC-11**: Where the person may only view, the empty space keeps the browser's menu. In a folder shared to edit the new item goes into the share.

## Decisions
- **The blank Word and Excel files are made in the browser** from the zip writer and a few lines of XML: no template file, no server change. The app does not edit them (loop 23 works on Office editors).
- **One dialog for every new item.** It replaces the form of the "New folder" button, which opened at the top of the page, away from a right click at the bottom.
- **One zip, made in the browser.** It is what the vault already does (AZ-4759), needs no server change, and a browser asks for permission on every further file of a multi-file download. The zip writer moves from `lib/vault` to `lib/transfer` and serves both.
- **A file is written into the zip as it arrives**, then its checksum is put into its header, or the file is taken out again when it does not match. The vault's way (each file whole in memory) would fail on large videos.
- **Without a save dialog (Firefox, Safari)** the zip is limited to the size those browsers check, 2 GiB; above it the row says so before anything is read.

## Out of scope
New items in the open vault's own page, editing Word and Excel files, Rename, Move and Delete in this menu (the row menu and the bar have them), the Vaults and "Shared with me" pages, links for several files, a server-made zip, a menu on touch screens (a long press selects there).
