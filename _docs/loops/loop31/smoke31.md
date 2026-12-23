# Loop 31 smoke — steady uploads to a vault, names of 256 letters (AZ-4778, AZ-4779)

LOCAL_URL: http://localhost:19600 (an acceptance stack of its own: `ACC_NAME=sunnycloud-acc31`, own data, target and ports; removed after the walk)
Branch: loop/31-vault-upload-progress

The server was built with `--features sunnycloud-server/vault`, the web with `WEB_VAULT_PAGE=1`. One person, Chromium.
Script: `_docs/loops/loop31/smoke31.mjs`

## Agent walk (2026-12-23, 11/11 PASS)

- [x] The list stays while 30 files are added, and does not move
- [x] The progress is at the bottom right and keeps its height
- [x] It counts up to the end
- [x] A name like the reported one (115 bytes) and one of 256 Ukrainian letters are added
- [x] The server sees one length for every name, and no name
- [x] After a reload the long name is read, and the file is saved under a name of 255 bytes with its extension
- [x] 257 letters are refused, in the panel and not at the top of the page
- [x] A folder of 256 letters takes a file, and the page does not grow sideways
- [x] The long form is refused outside a vault (422)
- [x] An ordinary upload still works
- [x] No page raised an error

## For the operator

Nothing to check. The phone app was not walked: only its core is changed (unit tests).
