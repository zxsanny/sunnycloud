# Design decisions: desktop change applier (AZ-3905)

## Settled by existing text

| question | rule | settled by |
|----------|------|------------|
| What happens to server changes while a pair is in a mass-delete hold | None is applied | `components/14_desktop_daemon/description.md` §5 step 6 ("nothing is sent or applied") |
| Whether the time of a file may order commits | Never | AC-8 ("by server order (not client clock)") |

## Asked

### D23: a server change behind a local change that may never be sent

**Needs attention because**: it changes a stated guarantee: "the cursor does not pass a pending row until its upload result is stored" (IT-14-3, AZ-3904 AC-4).
**Came up in**: AZ-3904, flagged concern (High); the design of AZ-3905
**Decision**: the daemon reads one list of server changes per account, with one saved position. A change of a file that also has an unsent local change has to wait. The wait can be without end: a file the server refuses (too large, quota), a hold nobody answers, a paused pair. Today the position would wait too.

**Evidence**: refused files stay `dirty` (`src/desktop/daemon/src/pair_worker/uploads.rs`, `outcome.rs`); one cursor per account (`src/desktop/daemon/src/local_index/store.rs`, `set_cursor`); a cursor older than 90 days gets `resync_required` (`contracts/05_sync_feed/change-feed.md`), and the merge after it uploads local-only files (`system-flows.md`, restore flow, steps 5 and 6).

| | A: store the waiting change, move the position on | B: hold the saved position, read ahead in memory |
|---|---|---|
| Reversible | yes: a table of the local index, which can be rebuilt | yes |
| If it is wrong | nothing lost: one path on one device stays old | after 90 days a full comparison with the server; a file deleted elsewhere while this computer was off comes back |
| Standard | as the index already keeps unfinished batches and held deletes | no new storage |
| Critical resource | none named; about 250 bytes per waiting change | none named; every start reads the list again from the waiting change |
| Automation | by itself | by itself |

**Simplest alternative**: B; it lost because of the full comparison on a computer that was never away.

**What goes wrong → what happens**

| What | A | B |
|------|---|---|
| Crash between storing the change and the position | The change is read and stored again | The change is read again |
| The position is saved first (a bug) | The change is lost without a trace; both writes go into one transaction | the same |
| The stored change is older than the upload that released it | It would put older content back, so stored changes are applied only after the list was read to its end | does not occur |
| The file is refused for months | Only this file stays old | Other files go on; the position ages |

**Recommendation**: A, decided by "an option that brings deleted data back loses".
**Second opinion**: A: agrees. It added: apply only after reading to the end; a waiting folder delete that turns live needs its content listed again; released deletes go through the guard as one batch; a new file in a folder deleted on the server must not wait for that folder.
**Outcome**: A (owner, 2026-12-10)
**Flagged**: no

### D24: the modification time of a file on the other computers

**Needs attention because**: it changes types shared by the desktop, Android and (later) iOS clients, as D11, D21 and D22 did.
**Came up in**: AZ-3905, "mtime set from the revision"
**Decision**: the design says a downloaded file gets its time from the revision. The server stores and returns it (`client_mtime`) and the web app sends it, but the shared client neither sends nor reads it.

**Evidence**: `src/components/11_http_api/src/registry/transfer/wire.rs` and `registry/tree/wire.rs` (`client_mtime`); `src/web/src/lib/transfer/engine.ts`; `src/sync-core/src/small/wire.rs:40` ("never sent"); `src/sync-core-proto/src/tree.rs` (`RevisionView` without it). Equal content is never sent again, so a time that was not sent cannot be added later.

| | A: send the file's own time and set it on download | B: the file gets the time of its download |
|---|---|---|
| Reversible | yes for reading; optional fields | no: the time of files uploaded until then is lost |
| If it is wrong | a wrong date on a file | a wrong date on every file |
| Standard | common in sync tools; the server already has the field | none |
| Critical resource | none named; about 45 bytes per upload, no extra request | 0 |
| Automation | by itself | by itself |

**Simplest alternative**: B; it lost because the dates cannot be recovered.

**Recommendation**: A, decided by "an option that loses data loses". Together with D22, which changes the same bindings.
**Second opinion**: A: agrees. It added: a time the server cannot read (a year over 9999) is left out, or one file blocks the uploads of the pair; setting the time is best effort; a batch saved before the change replays unchanged; an encrypted vault (v1.2) must not send it in plain text.
**Outcome**: A (owner, 2026-12-10)
**Flagged**: the vault point belongs to the vault tasks
