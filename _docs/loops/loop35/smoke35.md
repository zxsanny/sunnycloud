# Loop 35 smoke — files up to 500 GiB (AZ-4791)

LOCAL_URL: http://localhost:19600 (an acceptance stack of its own: `ACC_NAME=sunnycloud-acc35`, own data and ports; removed after the walk)
Branch: dev

One person of the mock sign-in, Chromium, the real server, a file of 1.4 GB (700 blocks, three pieces of progress). The server is
killed with SIGKILL in the middle of the upload. Script: `_docs/loops/loop35/smoke35.mjs`

## Agent walk (2026-12-24, 8/8 PASS)

- [x] 500 GiB and one byte is refused for its size (413)
- [x] 500 GiB passes the size limit; only the storage limit of the account stops it (507)
- [x] The server is killed in the middle, past the first piece: 425 of 700 blocks sent
- [x] After it the page offers to continue, and 5 blocks (10 MB) are sent again; at most 16 MiB are allowed
- [x] The file comes back unchanged
- [x] The finishing request of a 500 GiB file (256,000 blocks, 16.4 MiB) is read whole
- [x] 12 of them at once are all answered
- [x] The server uses 105 MB before and 356 MB at most

Not walked: a real file above 125 GiB (AC-6; needs about 300 GB free on a computer that is not zxstation).

Seen on the way, older than this loop: `_docs/02_tasks/backlog/stopped-uploads-after-a-failed-start.md`.

## For the operator
Nothing.
