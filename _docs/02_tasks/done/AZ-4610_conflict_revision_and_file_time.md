# Sync client: the conflict answer's revision id and the file's modification time

**Task**: AZ-4610_conflict_revision_and_file_time
**Name**: Sync client: conflict answer's revision id and the file's modification time
**Description**: The shared client types keep the revision of a conflict answer and carry the file's own time both ways
**Complexity**: 3 points
**Dependencies**: none
**Component**: 13_sync_core (sync-core-proto, sync-core; bindings), 14_desktop_daemon, 17_mobile_backup, shared/clock
**Tracker**: AZ-4610
**Epic**: AZ-3650
**Ref**: owner decisions D22 (`_docs/02_task_plans/az-3901-pair-worker/decisions.md`) and D24 (`_docs/02_task_plans/az-3905-change-applier/decisions.md`)

## Outcome
The server already stores and returns both values; no server, database or route change.

## Acceptance checks
- AC-1: `CommitOutcome::ConflictCopy` holds `revision_id`, the revision the commit gave the node. The daemon uses it as the base of the next edit and asks the server nothing more; mobile stores it as for a small file.
- AC-2: `POST /commits` and every entry of `POST /commits:batch` carry `client_mtime` when the host gave one; `POST /uploads` never does (a member the server does not know is refused there).
- AC-3: the desktop daemon and the mobile backup send the time of the content they hashed, for large and small files.
- AC-4: a batch saved before this change loads and replays without a time.
- AC-5: a finished download returns the revision's time, equal to the microsecond; a time no local file can carry is returned as none and does not fail the download.
- AC-6: the time text has one implementation, used by the server and the client (`sc_clock`).
- AC-7: the committed Kotlin bindings are regenerated and `scripts/ci/mobile-check-bindings.sh` passes.
- AC-8: contracts and `data_model.md` say what the field is for, that a changed time alone is not synced, and that a vault client must not send it.

## Not included
Setting the time on a downloaded file: AZ-3905.
