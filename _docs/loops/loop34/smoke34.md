# Loop 34 smoke — version history (AZ-4792 to AZ-4795)

LOCAL_URL: http://localhost:19600 (an acceptance stack of its own: `ACC_NAME=sunnycloud-acc34`, own data, target and ports; removed after the walk)
Branch: dev

Two people of the mock sign-in, Chromium, the real server. Script: `_docs/loops/loop34/smoke34.mjs`

## Agent walk (2026-12-24, 12/12 PASS)

- [x] A new file has no earlier version
- [x] After an edit the old content is an earlier version
- [x] It is downloaded, under the name of the file
- [x] Restore brings it back
- [x] What it replaced is in the list now
- [x] A person who may only view is not offered it, and the server refuses (403)
- [x] A person who may edit sees the versions, with the owner's name
- [x] While the owner has the file open, Restore is refused with the reason
- [x] Once it is closed the editor restores it for everybody
- [x] The owner sees who saved a version
- [x] A folder has no version history
- [x] No error on any page

The look was checked on a wide page and on 380 pixels; the first phone layout squeezed the text beside the buttons and was changed.
Not walked: a team file (same routes and right as a shared one), a desktop client that receives a restore (an ordinary feed change).

## For the operator
Nothing.
