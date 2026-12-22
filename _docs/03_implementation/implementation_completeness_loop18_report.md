# Product Implementation Completeness Gate, loop 18

**Date**: 2026-12-22. Method: the seven specs of the loop against code, tests and the real run (`_docs/loops/loop18/smoke18.md`).

## Result: PASS

| Task | Class | Evidence |
|------|-------|----------|
| AZ-4746 the mark, and what it means everywhere | DONE | `04/src/moved`, `tests/stored/moved.rs` |
| AZ-4747 copies of moved files are kept, files come back | DONE | `21/src/lent/{good_repo,step_repo}.rs`, `tests/lent/{moved,last_copies}.rs` |
| AZ-4748 the reading connection | DONE | `21/src/reading`, `21/src/lender/channel.rs`, `11/src/registry/storage_machine/channel.rs`, `tests/lent/reading.rs` |
| AZ-4749 moved files open | DONE | `04/src/reader/lent.rs`, `04/src/stored/relay.rs`, `tests/stored/lent.rs` |
| AZ-4750 files leave a full disk | DONE | `21/src/lent/{mover,move_repo}.rs`, `tests/lent/leave.rs` |
| AZ-4751 the shared space counts lent disks | DONE | `21/src/lent/{pool,pool_repo}.rs`, wired in `server/src/root/domain.rs` |
| AZ-4752 pages and texts | DONE | `web/src/lib/files/offline.ts`, `web/src/pages/lending`, `_docs/04_deploy/lend_disk_space.md` |

No stub, passthrough or fake stands in for a promised capability.

| Pipeline | State | Where it is wired |
|---|---|---|
| Leave: disk low → chosen → asked → proven → read → marked → deleted | WIRED | `lent_copy_janitor`, once a minute |
| Read: page → 04 → reading connection → program → verified chunk | WIRED | `root/storage.rs`, `root/data_servers.rs` |
| Return: too few good copies → asked back → checked → installed | WIRED | the same job, `lent_repair_intake` |
| Space: contact hours → pool → quota, upload form, admin page | WIRED | `root/domain.rs` |
