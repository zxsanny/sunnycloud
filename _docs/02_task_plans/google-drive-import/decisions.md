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

# AZ-4724 (keep in sync)

## D10 Each change becomes a step; a re-plan only when the change list cannot say what to do — spec
- **Settled by** the spec ("each change becomes the next step"; "an expired change token leads to a full re-plan")
  and scale: re-listing the whole Drive on every change would keep a 60,000-file Drive listing nonstop while one doc
  is edited. Drive's docs (read 2026-12-20): `changes.list` pages end with `newStartPageToken`; a file the person
  lost has `removed: true` and no `file`; tokens are documented as not expiring; nothing says a folder move changes
  its children, so a folder move is followed by moving the folder here.
- Steps (pure, `sync::sync_steps`): the last change of each item counts. Inside the run's folders a new file is
  copied; a changed file (`md5Checksum`, or time and size for Google types, against `google_drive_copies`) gets a
  new revision; a file or folder moved or renamed inside is moved or renamed here (`TreeService::update_node`);
  moved out, trashed or removed stays here. A folder not seen before appearing inside (new, or moved in with its
  content, which brings no changes of its own) is created here, the moves into it are followed, and the run is
  planned again: the plan copies what it holds and finds the moved files already there. A change list Google
  refuses (`Refused`, `NotFound`, an answer the server does not read) plans the run again too.
- Inside = the run's folder map (`google_drive_run_folders`: Drive folder id → its Drive parent and name, and the
  folder here) leads from the item's parent to a root (a chosen folder, the Drive's root, a top folder shared with
  the person; roots have no parent). A folder the plan skipped (vault, file in its place, refused or duplicate
  name) stays in the map without a folder here, so its changes are not taken for a new folder and its files are not
  followed.

## D11 The change token is taken when planning starts — auto-applied (safe to accept unread)
- The spec says "at the end of the first copy"; taken before the listing instead, so nothing changed during a long
  first copy is missed (a change already copied comes back as "already there"). Every plan (a re-plan too) takes a
  fresh one. Kept on the run whatever "Keep in sync" says, so turning it on later resumes from it.

## D12 State `syncing`; "Keep in sync" as two actions — auto-applied (safe to accept unread)
- After the last file a run with keep in sync on goes `syncing` (an active run: it blocks a second start, as
  planning, running and paused do); with it off, `done`. A sync with files to copy moves the run to `running`, and
  back to `syncing` at the end. `PATCH …/runs/current` gains `sync_on` and `sync_off`: off ends a syncing run
  (`done`) or clears the flag of a planning, running or paused one; on sets the flag, or brings a `done` run back to
  `syncing` from its kept token. Pause and resume apply to planning and running only; cancel also ends a syncing
  run.
- The start's choices gain `keep_in_sync` (default true); the run's `choices.keep_in_sync` is the live flag.
- `google_drive_sync_interval` (1 min): a syncing run is claimed once that long after its last read; Google busy
  (429, 5xx) waits one interval too, rather than the next 10 s cycle.

## D13 What sync does not follow — auto-applied (safe to accept unread)
- A file others newly share with the person, a top-level shared file (no parent in the run's folders), a new Form,
  Site or shortcut, and a file whose owner blocks downloads are not followed by sync; a new run (or a re-plan) lists
  them. A folder whose parent the person can no longer see is gone for them and stays here as it is.
- A move is followed only when Drive's parent or name differs from the one recorded at the copy
  (`google_drive_copies` and the folder map keep them), so a copy the person moved here stays where they put it
  until Drive moves the file. A move whose place here is taken, deleted or in a vault is left as it is (logged).
- A sync's file at a place where a different file is now gets a new revision of it, as a plan does; a folder or a
  vault in its place, a name the tree refuses, or a second new file of the same name in one folder, is a skipped row
  the person sees. A new file in a folder the person deleted here is not copied (the deletion is theirs); a re-plan,
  like a new run, brings such a folder back while Drive has it.

## D14 Progress goes through a notifier port shaped like `ThumbNotifier` — auto-applied (safe to accept unread)
- `contracts::DriveImportNotifier` (`notify`, `subscribe`); 03 announces after the commit that changed a run, 05's
  `InProcessDriveImportNotifier` (one process-wide broadcast, 64 announcements) carries it, and each realtime socket
  subscribes before `Hello` and keeps its own account's. Same shape and the same wiring as the preview events, so no
  new mechanism; undone by swapping the port's implementation.

## D15 A new frame `DriveImport` 0x25 with the whole picture each time — auto-applied (safe to accept unread)
- Each frame carries the state, failure, counts, skipped count, the first 100 skipped files with their reasons and
  the time left, so a lost frame costs nothing and a lag needs no `Reset` (a lagged subscription goes on with the
  newest). The web ignores unknown frame types, so the number can be dropped without breaking an older page.

## D16 Throttle and time left in the copy cycle, with no stored state — auto-applied (safe to accept unread)
- The job announces after a step that changed the state, and while it copies at most once per
  `google_drive_progress_interval` (1 s, a config key like every product wait); the person's start and actions are
  announced by the service. The time left is the rest of the bytes at the pace of the copy since the job took the
  run up (bytes then and the time since, kept in the copy loop), rounded up to whole seconds on the wire; none before
  a byte was copied or outside the copy. Nothing new is stored; undone locally in `copying.rs` and `progress.rs`.
- The first skipped files are read with a partial index on the skipped rows
  (`google_drive_run_files_skipped_idx`), so a run with many files does not scan them each second.

## D17 How the person picks Drive folders — needs attention, answered A (owner, 2026-12-20; `_docs/OPERATOR_TODO.md` D58)
- Situation: the feature and AZ-4726 Outcome 2 offer "the whole Drive or chosen folders"; the start route takes Drive
  folder ids (`google_drive_import.md` Shape, `folders`), but nothing lists the person's Drive folders, and the web
  app holds no token (`16_web_app/description.md:16` "Out: … any token handling in JS"; CSP `connect-src 'self'`,
  `:117`), so Google's own Picker is out. A chosen id the listing does not find is dropped without a word
  (`03_transfer/src/import/drive/listing.rs:200-206`).
- A (recommended): a read-only route `GET /api/v1/imports/google-drive/folders?parent=<id>` (03 `DriveSource`
  lists one folder's subfolders with the person's token; ids checked against `[A-Za-z0-9_-]`), and a picker on the
  page that steps into folders like the files page's move dialog. Reversible: yes (an added route). If wrong:
  nothing (the person's own folder names, read-only). Standard: `DriveSource`, `DriveAccess`, the imports routes,
  the move dialog. Cost: about 1-2 days over contracts, 03, 11, OpenAPI and 16; each step costs one Google call.
  Automation: none needed. A new task in this loop after AZ-4726.
- B: whole Drive only for now; folders later or never. Reversible: yes. Cost: 0. The person who wants one folder
  copies everything.
- C: the person pastes Drive folder links. No server change; manual; a wrong link copies nothing and says nothing;
  the page cannot show the folders' names.
- Second opinion (independent agent, 2026-12-20): chose A, the same route and picker; it adds that a chosen folder
  Drive no longer has should be reported, not dropped silently, and that folders shared with the person are not
  under My Drive (the "Include files shared with me" switch covers them).
- Meanwhile AZ-4726 builds the page with "Whole Drive"; the folder choice is added when this is decided.

## D18 The REST run and the frame carry what the page shows — auto-applied (safe to accept unread)
- Found building AZ-4726: after a reload the REST run had the skipped count but not the list, and the frame had no
  free space, so neither "50 skipped (see list)" after a reload nor "This needs 398 GB. You have 1.2 TB free." when
  planning ends could be shown. `DriveRun` gains `first_skipped` (the same first 100 the frame names, read the same
  way) and the announcement gains `free_bytes` (the frame's optional group, beside the time left).
- Reversible: yes (neither the frame nor the field is released: `dev` is not pushed since AZ-4725). If wrong:
  nothing (the person's own data, to their own sockets). Standard: `run_repo::first_skipped` and the frame's
  optional group already exist. Cost: none named. Not a sensitive topic.

## D19 An erased account's Drive grant at Google — needs attention (tokens), answered A (owner, 2026-12-20; `_docs/OPERATOR_TODO.md` D59)
- Situation: disconnect deletes the row, then asks Google to revoke the token (`01_identity/src/drive.rs:285-323`,
  AZ-4722 AC-3). An account erase deletes the row with the account's identity rows (`account_repo.rs:66-67`, inside the
  purger's claim transaction, `07_admin/src/purge_step.rs:78-92`) and asks Google nothing. The grant stays at Google
  until the person removes it; database copies taken earlier keep the sealed token (`data_model.md:389`), and data
  servers keep daily database copies and the master key (ADR-019 D6, D12). Found in batch 278 (discovery 7); feature
  assessment loop 10, gap G2.
- A (recommended): revoke during the erase, best effort, as disconnect does. On the purger's first pass over a
  `deleting` account, outside its transaction, a small 01 port deletes the row (only while the account is
  `deleting`) and asks Google to revoke within `provider_timeout`; a failure is logged; the delete at finalize stays as
  the backstop. Reversible: yes (no schema, wire or client change). If wrong: nothing (a revoke only removes access;
  the `deleting` guard keeps it off live accounts). Standard: the disconnect path; revoking at account deletion is
  common practice (Google's OAuth guidance, Apple's account-deletion rule). Cost: about 70 lines plus tests over
  contracts, 01, 07 and 12, a minor version of the purger contract; one outbound call per erased account that has a
  connection, at most `provider_timeout` (10 s) against the 15-minute erase deadline. Automation: by itself.
- B: as today, and say so in the contract and on the delete-account page. Reversible: yes. If wrong: leak: an earlier
  database copy with the master key and the Drive client secret is a working read credential to the whole Drive until
  Google expires it. Cost: 0 code. Manual step: the person removes sunnycloud at Google, and may not know when an
  operator erased the account.
- Second opinion (independent agent, 2026-12-20): chose A. It placed the revoke in the purger's first pass, outside
  the claim transaction (a hook inside `erase_batch` would call Google inside an open transaction), and added the
  database-copies argument. Agrees.
- Related, not decided here: an admin reset (`operator_identity_ops.md:42`) revokes sessions, device tokens and
  identities but leaves a Drive connection in place (raised by the second opinion of D20).

## D20 Drive connections in the audit log — needs attention (security audit trail), answered A (owner, 2026-12-20; `_docs/OPERATOR_TODO.md` D60)
- Situation: 01 writes its mandatory events (owner decision 2026-11-13: account created, provider linked, sessions
  revoked, admin reset, identity re-bound) with `record_in` in the change's transaction (`audit_events.rs:3-8`,
  `sign_in/link.rs:114`). Connecting, reconnecting and disconnecting Google Drive write only INFO log lines with the
  account id and no session id (`drive.rs:266`, `:294`). Found in batch 278 (discovery 7); feature assessment loop 10,
  gap G3.
- A (recommended): two events written like "provider linked": "google drive connected" (a new or renewed connection)
  and "google drive disconnected", each in the transaction that saves or deletes the connection, kind `sign_in` with
  the action in its detail; the account and the acting session only, no Google address, no token; no event per token
  use or for "reconnect needed". Reversible: yes (server code only; rows already written stay). If wrong: nothing
  leaks (the detail holds ids and codes only); a failing audit write blocks that connect or disconnect, as for
  provider linked. Standard: the provider-linked pattern. Cost: two builders, a writer field, two call sites, tests,
  four doc lines; one insert per connect or disconnect. Automation: by itself.
- B: no audit; the INFO log lines stay the only record, without the acting session, kept as long as the host keeps
  its logs.
- Second opinion (independent agent, 2026-12-20): chose A, the same two events and mechanism. Agrees.
- If D19 and D20 are both A: one small task in this loop (about 3 points), "Google Drive connection: revoke at erase,
  audit events", then the feature assessment again.
