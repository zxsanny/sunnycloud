# Loop 23 smoke — several people edit text and code files (AZ-4766 to AZ-4770)

LOCAL_URL: http://localhost:18830 (an acceptance stack of its own: `ACC_NAME=sunnycloud-acc23`, own data, target and ports; removed after the walk)
Branch: loop/23-office-editors

Two people of the mock sign-in, Chromium, the real server. Script: `_docs/loops/loop23/smoke23.mjs`

## Agent walk (2026-12-23, 14/14 PASS)

- [x] html, py, sh, cmd, svg, css and js files open with colours
- [x] A page and a picture with a script open as source; nothing in them runs
- [x] A file that is not text is refused with the reason
- [x] Each person sees who else has the file open, and where their cursor is
- [x] Both type at once; both see one text with everything
- [x] It is saved by itself and keeps the file's CRLF line ends
- [x] What is typed offline arrives when the connection is back
- [x] The API is killed before a save: nothing confirmed is lost
- [x] Both go on after the restart in the same text
- [x] A person set to "may only view" sees changes and makes none
- [x] A 3 MB paste is taken back and said; the text stays
- [x] An edit made just before the file went to the trash is in the file after it is restored
- [x] No conflict copy was made
- [x] No page raised an error and the content policy held

The first run showed 5 failures by a mistake in the script: it read the name at the other person's cursor as text. It was
repeated on a fresh database.

Not checked: Caddy itself in front of the server (the stack's proxy is Bun). Its new route rule was tried in a throwaway
Caddy with seven addresses. Safari and Firefox were not tried.

## For the operator

Nothing to check.
