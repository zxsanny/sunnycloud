# Feature assessment — loop 13 (AZ-4733)

| angle | where intended | covered by | status |
|---|---|---|---|
| The footer shows the real free space, not 107 GB | owner's question, AC-1, AC-5 | smoke steps 2 and 6 | covered |
| The space is shared by the people of the server | owner 2026-12-21, AC-1, AC-2 | IT-07a-15, smoke step 3 | covered |
| Several uploads at once never pass the floor | AC-2 | `03_transfer/tests/transfer/volume_floor` | covered |
| A person can still be held to less | AC-3 | IT-07a-16, smoke step 4 | covered |
| Strangers who sign up keep 5 GiB and do not see the disk | AC-3, D5 | IT-07a-16 | covered |
| An installation with a default is unchanged | AC-4 | IT-07a-17, the existing suites | covered |
| Phones and desktops without an update | D4 | they read `used` and `effective_limit` only | covered |
| Free space of every member's devices | owner 2026-12-21 | queue item `storage-machines-of-members` | next loops |
| Family sees each other's files | owner 2026-12-21 | queue item `team-folders-on-sharing` | next loop |

Verdict: **COMPLETE** for this item; the two last rows are items of their own in the queue.
