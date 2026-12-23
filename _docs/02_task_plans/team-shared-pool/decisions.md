# Decisions: team-shared-pool (loop 13)

| id | decision | why | label |
|---|---|---|---|
| D1 | `default_quota` unset means the shared space, and unset is the new default. Set, it works as before. | The owner asked for a shared quota from real free space (2026-12-21); undone by one setting | safe to accept unread |
| D2 | The ledger does not count the pool. The disk decides: 04 already checks the floor under one lock and preallocates the file. | A second count across accounts would need a system-scope sum or a global lock and could disagree with the disk | safe to accept unread |
| D3 | With `blob_preallocate = false` (not the default, not used on the server) a running upload does not hold its space. | Existing behaviour of the floor check (`writer/mod.rs`, `create_blob`) | safe to accept unread |
| D4 | `effective_limit` = used + reserved + free for these people, so phones and desktops need no update. | They read only `used` and `effective_limit` | safe to accept unread |
| D5 | Sign-ups never learn the disk's free space: `shared_free` is null for anyone with an own limit. | Strangers can sign up | safe to accept unread |
