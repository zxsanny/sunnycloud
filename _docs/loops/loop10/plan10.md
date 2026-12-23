# Autodev Loop Plan — Loop 10

loop: 10
kind: product
confirmed: true
branch: dev
ship: false
origin: operator

Work: the Google Drive import epic AZ-4721, all five tasks (21 points). The operator named it the work of this session
(chat, 2026-12-19). This loop runs from a second main session in the Mac clone, beside zxstation's main session, both on
`dev` (operator, 2026-12-19: "in case of troubles it would be just a merge a bit more difficult"). The claim is pushed at
once so zxstation's next fetch sees the five specs taken and loop 10 used.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | already decomposed: AZ-4722..AZ-4726 in `_dependencies_table.md` |
| implement | 10 | Implement | yes | AZ-4722, then AZ-4723, then AZ-4724 and AZ-4725, then AZ-4726 (dependency order) |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | new acceptance checks in all five tasks |
| update-docs | 13 | Update Docs | yes | new routes under `/api/v1/imports/google-drive`, a background job per connected account, realtime frames, two secret files |
| security | 14 | Security Audit | yes | `full` pre-selected: OAuth tokens and a client secret, outbound calls to Google, untrusted names from Drive, a new background job, complexity 21 |
| performance | 15 | Performance Test | no | no latency or throughput acceptance check |
| local-deploy | — | Local deploy | yes | always (see Needs: the acceptance stack runs on zxstation only) |
| smoke | — | Smoke | yes | the routes without a client (`feature_off`), the web page, and a real connect plus a small import where Google's redirect allows it |
| deploy | 16 | Deploy | no | not a ship loop unless the operator asks for the rig deploy |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | new tables only, no cutover |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation

### Order of work
1. Batch 276, AZ-4722 contracts (module-layout rule 6; two commits, one per provider): 04's `SecretSealer` and
   `SealedSecret` (`contracts/src/blobstore/keys.rs`), then 01's `DriveConnectionService`, `DriveAccess` and their
   types (`contracts/src/identity/google_drive.rs`).
2. Batch 277, AZ-4722 in 04: `SecretSealer` for `MasterKeyring` (a fixed label before the caller's AAD).
3. Batch 278, AZ-4722 in 01: `IdentityDriveConnections` (config rows, the `google_drive_connections` table with RLS,
   the session-bound one-time state, refresh, revoke, the doctor finding).
4. Batch 279, AZ-4722 in 11 and 12: the four routes, `feature_off`, the wiring of both ports. Done with it: the two
   secret files in `deploy/compose.yml`, the rig override and `rig-secrets.sh` (created empty); `feature_off` in the sync
   client's table; the OpenAPI snapshot and the web client regenerated.
5. Batch 280, AZ-4723: contracts first (`DriveImportService`, `6d78bd90`; `ListingRefused`), then 03's
   `import/drive/` (the Drive v3 client, the listing and its plan over the folder import's, the runs tables, the
   service and the job on 12's scheduler with a lease claim), 11's three routes under `/imports/google-drive/runs`
   with two new 409 codes, 12's wiring, the OpenAPI snapshot and the web client. Decisions:
   `_docs/02_task_plans/google-drive-import/decisions.md` D1-D9.
6. Batch 281, AZ-4724: contracts first (`keep_in_sync`, `syncing`, `sync_on` / `sync_off`, `923ab826`), a new
   migration (the run's token, flag and next read; the folder map table; the Drive place of a planned file and a
   copy), then 03: the change calls (`changes.rs`), the pure steps (`sync.rs`), the sync tick (`syncing.rs`, a
   re-plan for a refused token or a new folder), the token and the folder map stored with each plan, the claim of a
   due syncing run, `google_drive_sync_interval`; 11's start body, actions and run state; the OpenAPI snapshot and
   the web client. Decisions D10-D13.
7. Batch 282, AZ-4725: contracts first (`DriveImportProgress`, `DriveImportNotifier`, `realtime.md` `DriveImport`
   0x25, `4a431368`), then 03's `progress.rs` (the announcement read after each commit that changed a run: the
   service's start and actions, the job's state changes and the end of a step that copied files, at most once per
   `google_drive_progress_interval` while copying, with the time left), a partial index for the first skipped files,
   05's `InProcessDriveImportNotifier`, 11's `DriveImport` frame and socket arm, the server's one notifier, the web
   decoder and `followDriveImport`. Decisions D14-D16.
8. Batch 283, AZ-4726: contracts first (`DriveRun.first_skipped`, `DriveImportProgress.free_bytes`, `18c79b52`), the
   server side (`75448e44`: the run body's skipped list, the frame's `present` bit 1, the vectors, the OpenAPI
   snapshot and client), then the page at `/imports/google-drive` (`pages/import/view.ts` and five cards, the route,
   the nav's Import item, the six Drive calls). Whole Drive only: the folder choice is decision D17 (open, D58).
   Decisions D17-D18.
9. Batch 284, assessment round 1 (D17, D19, D20), on zxstation: AZ-4731, the folder picker (contracts'
   `DriveImportService::folders` and `DriveFolderEntry`; 03's `folders.rs` and `child_folders`, a chosen folder Google
   no longer has listed as skipped, malformed ids refused at start; 11's `GET /imports/google-drive/folders`; the
   OpenAPI snapshot and client; the web `FolderPicker` and `picker.ts` on the Choose card), and AZ-4732 (contracts'
   `DriveGrantRevoker`; 01's revoke of an erased account's grant and the two audit events written in the change's
   transaction; 07's purger revokes first; the server wiring). Report `batch_284_loop10_report.md`.

### Proof
- `src/contracts/tests/google_drive.rs`, `src/contracts/tests/blob_errors.rs`: no token or sealed byte is printed.
- AZ-4722 ACs 1-4: 01 tests on the real PostgreSQL against the in-process provider (refresh and revoke added to it).
- The routes: `11_http_api/tests/it/identity/google_drive.rs` and the CSRF and IDOR matrices.
- AZ-4723 ACs 1-3: `03_transfer/src/import/drive/{plan_tests,listing_tests}.rs`; against PostgreSQL with a fake
  Google `03_transfer/tests/transfer/drive_import.rs` (a whole run, a second run, pause, resume, cancel, a restart,
  no space, a disconnect, a refused listing, the erase); the routes `11_http_api/tests/it/identity/google_drive_runs.rs`.
- AZ-4724 AC-1 (a change list into steps): `03_transfer/src/import/drive/sync_tests.rs`; AC-2 (a refused token
  re-plans, no full re-copy): `syncing.rs`'s unit test and, against PostgreSQL with the fake Google's change list,
  `03_transfer/tests/transfer/drive_sync.rs` (new, changed, trashed, moved, renamed, a new folder, a refused token,
  sync off and on, the interval); the sync switches in `plan_tests.rs` and the routes test.
- AZ-4725 AC-1 (the frame carries counts, time left and skipped reasons, to the owner only):
  `03_transfer/src/import/drive/progress_tests.rs`, `11_http_api/src/realtime/drive_frames/tests.rs` (the shared vectors
  `drive_import_*`), `11_http_api/tests/it/realtime/drive_import.rs`, the web `frames.drive.test.ts`; AC-2 (about once a
  second, a state change at once): `progress_tests.rs` and, on PostgreSQL, `03_transfer/tests/transfer/drive_progress.rs`.
- AZ-4726 check 1 (each state's actions): `web/src/pages/import/view.test.ts` and the page tests per state; check 2
  (progress only from frames, no timer asks the server): `GoogleDriveImportPage.test.ts` with every timer faked and 10
  minutes passed; check 3 (disconnect asks, one delete): the same file. Not run on this Mac (Risks).
- AZ-4731 (pick folders, a missing one skipped): `03_transfer/src/import/drive/folders.rs`, `listing_tests.rs`,
  `plan_tests.rs`, `drive_import.rs` (a malformed id refused), `11_http_api/tests/it/identity/google_drive_folders.rs`,
  the port table, the web `picker.test.ts`.
- AZ-4732 (revoke at erase, two audit events): `01_identity/tests/google_drive_erase.rs`,
  `07_admin/tests/purger/drive_grant.rs`.

### Risks
- The CI-parity gate cannot pass on macOS (gotcha `workspace-clippy-on-macos.md`): `dev` is not pushed until the
  Linux legs are green by the route the operator picks. The web legs (lint, typecheck, vitest) do not run on this Mac
  either: its bun is older than the lockfile (gotcha `mac-bun-too-old-for-the-lockfile.md`), so the web side of
  AZ-4725 and AZ-4726 is checked on that same route.
- A release install needs the two secret files before its next deploy (Compose refuses a missing file): rig has them.
- Retiring a master key strands sealed refresh tokens (`rewrap_batch` covers `blobs` only): `access_token` then
  answers "reconnect needed".

## Assessment rounds

| round | verdict | new specs | report |
|-------|---------|-----------|--------|
| 1 | CLARIFY | answered 2026-12-20, all A; specs written on zxstation: AZ-4731 the Drive folder picker (D17, 5 pts), AZ-4732 revoke at erase and audit events (D19, D20, 3 pts) | _docs/loops/loop10/assessment10.md |
| 2 | COMPLETE | none: batch 284 (AZ-4731, AZ-4732) covers G1-G3 | _docs/loops/loop10/assessment10.md |

## Needs

| need | for | verified by | status |
|------|-----|-------------|--------|
| Google OAuth client, Drive API on, scope `drive.readonly` (N21) | smoke: a real connect and import | file names on rig (`_docs/04_deploy/google_drive_import_setup.md` step 7) | ok (closed 2026-12-19) |
| A stack the client may return to: the client's only redirect is `https://drive.zxsanny.com/api/v1/imports/google-drive/callback` | smoke: a real connect and import | the redirect list in the setup doc | open: a real connect works on rig only; decide at P3 (smoke on the local stack without Google, or a rig deploy) |
| The acceptance stack (`scripts/dev/acceptance-up.sh`) | local-deploy, smoke, browser specs | it starts processes with `systemd-run --user` | open: Linux only, runs on zxstation, not on this Mac |

## Resumed on zxstation (2026-12-20)

The Mac session's loop 10 pointer was never pushed; the operator asked to finish loop 10 in zxstation's main session.
From here `_docs/_autodev_state.md` points at loop 10 on zxstation, and the Linux CI-parity and web legs run here.

## State pointer

`_docs/_autodev_state.md` is tracked and zxstation's main session writes its own pointer and its `## Worktrees` registry
there. This session keeps its loop 10 pointer in that file on disk only: it syncs with `git pull --rebase --autostash`,
resolves a conflict in that file by keeping zxstation's text plus this `## Current Step`, and restores the file to
`origin/dev`'s version before every commit, so its pointer is never pushed over zxstation's. The loop's history is this
plan and `record10.md`.
