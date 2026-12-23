# Loop 27 smoke — right-click menus of the Files page (AZ-4762)

LOCAL_URL: http://localhost:19600 (an acceptance stack of its own: `ACC_NAME=sunnycloud-acc27`, own data, target and ports; removed after the walk)
Branch: loop/27-files-context-menu, code at 552af845

Two people of the mock sign-in, Chromium, the real server. Script: `_docs/loops/loop27/smoke27.mjs`

## Agent walk (2026-12-23, 14/14 PASS)

- [x] The empty space at the bottom of an empty folder: New Text Document, New Docx Document, New Excel Document, New Folder
- [x] All four are made, the newest is selected, and they are there after a reload
- [x] The new text opens in the editor
- [x] A taken name is refused in the dialog
- [x] A right click on an entry outside the selection is about that entry
- [x] A file and a folder come as one zip, which Python's zipfile accepts
- [x] The transfers panel says it was checked
- [x] One file comes as it is
- [x] One step shares two items, and nothing else
- [x] In a received folder: Open and Download; the zip comes through the share
- [x] A person who may only view gets no menu for new items
- [x] Shift+F10 opens the menu; after Escape the list's keys work on
- [x] The photo grid has the menu; Open enters the folder
- [x] No page raised an error

The first run stopped at check 8 by a mistake in the script (two items were still selected, so the menu rightly said
"Download 2 items"); it was repeated on a fresh database.

Not checked: the blank files in Word and Excel themselves (not on this computer). python-docx and openpyxl open, change
and save them.

## For the operator

Nothing to check.
