# Design decisions: desktop pair worker (AZ-3901)

## Settled by existing text

| question | rule | settled by |
|----------|------|------------|
| What the index records after a stale edit | The file's own node holds the local content as its current revision; the older content moved to the copy. The entry is `synced` with the answer's node and revision. The state `conflict` is never written after an upload: AZ-3905 would defer every later row of the path and nothing would release it | `contracts/03_transfer/commit_service.md:36`, `src/components/02_tree/src/conflict.rs:155` |
| What it records when a new file's name was taken (`copy == node`) | The local path maps to the new node; only the server's name differs. AZ-3905 applies the name as a local move | `contracts/03_transfer/commit_service.md:37` |
| How an unfinished batch is continued | The saved commit is sent again unchanged; members the server no longer has go into a new batch. `resume_batches` is not used: it drops changed members and commits a shorter list under the same id | `contracts/03_transfer/client_protocol.md` §2.4, `src/sync-core/src/small/run.rs` (`run_batch`, `shrunk`) |
| Which pair a batch belongs to | `batch.pair_id`; the migration omitted it | `data_model.md` §11 |
| When an upload checkpoint is deleted | In the transaction that writes the entry, by the worker. The pair's `CheckpointStore` view ignores the core's own `clear`, which runs before the result reaches the host | `data_model.md` §11 ("deleted when the commit is acknowledged"), `src/sync-core/src/upload/mod.rs` (`finish`) |

## Asked

### D22: the conflict answer's revision id

**Needs attention because**: it changes a type shared by the desktop, Android and (later) iOS clients, as D11 and D21 did.
**Came up in**: the design of AZ-3901, outcome handling
**Decision**: after a conflict the server answers node, revision and copy. The client type `CommitOutcome::ConflictCopy` keeps node and copy and drops the revision. The worker needs it as the base of the next edit; without it that edit makes another conflict copy.

**Evidence**: the server sends it (`src/components/11_http_api/src/registry/transfer/wire.rs`, `committed`); the type drops it (`src/sync-core-proto/src/transfer.rs:32`). Consumers: `src/mobile_backup/src/backup/pipeline.rs:393` (stores no revision today), `src/sync-core/tests/upload_commit.rs:185,218`, `src/sync-core/tests/real_stack/tree.rs:148,214`, `src/sync-core-proto/tests/dto.rs:279`, the Kotlin bindings. Small files are not affected: `EntryResult::Committed` has the revision.

| | A: add `revision_id` to the type | B: ask the server once more |
|---|---|---|
| Reversible | costly after a mobile release (breaking for the bindings), free today: no app is released | yes: daemon code only |
| If it is wrong | nothing | extra conflict copies, when the file changes on the server between the answer and the question |
| Standard | same shape as `Published` and the small-file result | `lookup_revisions` is documented for the reinstall rebuild only |
| Critical resource | none named | none named; one extra request per large-file conflict |
| Automation | by itself | by itself |

**Simplest alternative**: B, no contract change; it lost because of the gap between the two requests.

**Recommendation**: A, decided by the simpler option (the value is already in the answer)
**Second opinion**: A: agrees
**Outcome**: waiting: OPERATOR_TODO D22. Until then the worker does B, which needs no contract change (`src/desktop/daemon/src/pair_worker/uploads.rs`, `send_large`). When the file changed in between, the worker knows no revision: the next edit makes one more conflict copy, and a local delete is not sent. A removes that request and that gap
**Flagged**: no
