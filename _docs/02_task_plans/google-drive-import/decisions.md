# Decisions: Google Drive import (loop 10)

Epic AZ-4721. Queue item: `_docs/02_tasks/backlog/google-drive-import.md`. Decisions of AZ-4722 (the connection) are in
its batch reports (`_docs/03_implementation/batch_27{6..9}_loop10_report.md`); these are AZ-4723's (the run).

## D1 The background job is a janitor on 12's scheduler — settled by the code
- **Settled by** the task spec ("runs with the browser closed, goes on after a server restart") and `coderule.md`
  ("every new hosted service … justify"): 12 already schedules 03's janitors (`server/src/root/lists.rs`, `every(…)`),
  so the job is one more `Janitor`, no new hosted service. A cycle claims one run with a lease
  (`janitor_repo::claim_drive_run`, `FOR UPDATE SKIP LOCKED`, the run never claimed or handed back longest ago first),
  works on it for `google_drive_import_cycle_budget` (5 min) and hands it back, so the people's runs take turns. The
  lease (`google_drive_import_lease`, 10 min) is renewed every third of it while a file copies, so a restarted server
  takes a run over only once the claim ran out.
- Undo: a dedicated worker task; the tables stay.

## D2 The plan is stored per run — settled by the spec
- **Settled by** the spec ("goes on after a server restart from its last committed file") and contract rule 5.
  `google_drive_run_files` holds the plan in copy order; a file is `writing` while it copies. After a restart a
  `writing` file is counted when the tree shows its commit landed (a file at the place whose revision is not the one it
  replaces and whose time matches Google's to the second), and copied again otherwise.
- Undo: none needed; the rows go with the run.

## D3 What earlier runs copied is kept — settled by the spec
- **Settled by** acceptance check 1 (`md5Checksum` for binary files, modification time and size for Google types).
  The tree holds neither, so `google_drive_copies` keeps, per Drive file id, the node made and Google's values then.
  A file at the place that no run copied is compared as the folder import does (binary: size and time; an export: time
  only, its size is known only once exported).

## D4 The space check runs in the job, before any copy — auto-applied (safe to accept unread)
- Listing a large Drive takes minutes, longer than a request may wait, so `start` answers 201 at once with the run in
  `planning`; the job lists and plans, and new bytes above the free space end the run `failed: no_space` with both
  numbers (`bytes_total`, `free_bytes`) before any file is created or copied. The spec's "not enough space refuses the
  start" holds in effect: nothing is copied. Contract rule 2.
- Reversible: yes. If wrong: the page shows the refusal a few seconds later instead of on the button. Undo: none.

## D5 The token is asked for at each claim — auto-applied (safe to accept unread)
- 01 refreshes at Google on every `access_token` call, so asking per file would be one Google token call per file. The
  job asks once each time it takes a run up. 01's disconnect revokes the grant at Google, so the held token fails at
  the next file; when the revocation failed, the run still ends within one cycle (5 min). Contract rule 6.

## D6 Exports in memory, binary files streamed — auto-applied (safe to accept unread)
- Google refuses exports above 10 MB (`exportSizeLimitExceeded`), so an export is read whole (bounded at 11 MB) and
  written with its real size; a binary file streams `alt=media` into `import_file`. A download that breaks midway is
  skipped "changed while reading" and tried by the next run, as the folder import does.

## D7 Wire codes — auto-applied (safe to accept unread)
- Two new 409 codes: `import_state_conflict` (a start while a run is active; an action the state does not allow) and
  `reconnect_needed` (Google refused the stored token). No connection and no run are 404 `not_found`; a target name
  the tree refuses is its own 422 `invalid_name`. `GET …/runs/current` is 404 when the person never started a run.
  `current` is the active run, else the latest.

## D8 Google behind a trait — auto-applied (safe to accept unread)
- The job calls Google through `DriveSource`, public in 03 so the integration tests hand the job a fake Google over a
  real PostgreSQL; production builds it with `google_drive_import`. The client follows 01's: rustls with the platform
  verifier, HTTPS only, no redirect followed, no proxy, the file id one encoded path segment.

## D9 A refused listing ends the run — auto-applied (safe to accept unread)
- Found in review: a listing Google refuses (a 403 that is not a rate limit, a 400 for an expired page token) or
  answers in a shape the server does not read left the run in `planning`, and every cycle (10 s) listed the whole
  Drive again up to the failing page. Now it ends the run `failed: listing_refused` (a new value of
  `DriveRunFailure`, contract 1.1.0); Google busy (429, 5xx, no answer) still waits for the next cycle.
- Reversible: yes. If wrong: a run whose listing Google refused once must be started again by the person.
