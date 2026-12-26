---
kind: process
created: 2026-12-20T14:00Z
---
# Check: the nightly settings-release job passes five nights in a row (AZ-4730 WD-4)

Blocked action: none; this waits for five nightly runs after `dev` carries AZ-4730.
Replay: `gh run list --workflow ci.yml --event schedule --limit 7 --json conclusion,createdAt,databaseId` and the
`settings-release` job of each run (`gh run view <id> --json jobs`). Five `success` in a row → delete this file and note
it in the next loop record. A STALLED failure → a queue item with the run id.
Reason: the nightly job runs only on schedule.

Seen 2026-12-26: success on 12-21 and 12-22, cancelled 12-23, startup failure 12-24, success 12-25 and 12-26. The count starts at 12-25.
