# Loop 26 smoke — the open vault works like a regular folder (AZ-4761)

LOCAL_URL: http://localhost:19500 (an acceptance stack of its own: `ACC_NAME=sunnycloud-acc26`, own data, target and ports; removed after the walk)
Branch: loop/26-vault-like-folder

The server was built with `--features sunnycloud-server/vault`, the web with `WEB_VAULT_PAGE=1`. Two people, Chromium.
Script: `_docs/loops/loop26/smoke26.mjs`

## Agent walk (2026-12-23, 11/11 PASS)

- [x] A click selects a file or a folder and opens nothing
- [x] Ctrl+click adds one
- [x] Shift+click selects the range
- [x] The arrow keys move and extend the selection
- [x] A double click downloads a file, decrypted
- [x] Two files move together; a double click enters the folder, where nothing is selected
- [x] Two files are deleted together after the ordinary question
- [x] A person who may only view selects, and gets no Move or Delete
- [x] A tap on a phone opens at once
- [x] The Files page is as before
- [x] No page raised an error

## For the operator

Nothing to check.
