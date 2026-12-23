# Code Review Report
**Batch**: 283 (AZ-4726) | **Date**: 2026-12-20 | **Verdict**: PASS_WITH_WARNINGS

Scope: contracts `google_drive.rs` (`18c79b52`: `DriveRun.first_skipped`, `DriveImportProgress.free_bytes`) with
`google_drive_import.md` 1.4.0 and `realtime.md` 0.6.2; `75448e44`: 03 `run_repo.rs` (`view_of`), `progress.rs`,
`service.rs` (the boxed `Acted::Done`), their tests; 05 `drive_progress.rs`; 11 `registry/imports.rs` (the run body
and schema), `realtime/drive_frames.rs` (bit 1 `free_bytes`), the shared vectors and the route tests; the OpenAPI
snapshot and `schema.d.ts` (regenerated); the web frame decoder (`schemes.ts`, `frames.ts`, two tests). This batch's
web page: `pages/GoogleDriveImportPage.svelte` (+ test), `pages/import/` (`view.ts` + test, `ConnectionCard`,
`ChooseCard`, `ProgressCard`, `DoneCard`, `SkippedList`), `app/routes.ts` (+ test), `pages/shell/nav.ts`,
`lib/api/client.ts` and `index.ts` (the six Drive calls); the 16 description; decisions D17 and D18.

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| F1 | Medium | Bug | src/web/src/pages/GoogleDriveImportPage.svelte (`loadRun`) | A failed read of the run was dropped, and the page offered Start beside a run it could not see |
| F2 | Low | Bug | src/web/src/pages/GoogleDriveImportPage.svelte (`connect`) | An authorization address the app does not follow did nothing, with no message |
| F3 | Low | Bug | src/web/src/pages/GoogleDriveImportPage.svelte (`pushed`) | A run started elsewhere while the form was open brought the form back when it ended |
| F4 | Low | Bug | src/web/src/pages/GoogleDriveImportPage.svelte | A local named `state` beside the `$state` rune |
| F5 | Low | Spec-Gap | AZ-4726 outcome 2 ("whole Drive or chosen folders") | Only the whole Drive can be chosen |
| F6 | Low | Spec-Gap | AZ-4726 outcome 2 ("the space check result before Start") | The space check shows seconds after Start |
| F7 | Low | Spec-Gap | AZ-4726 title ("Settings → Import") | The app has no Settings section |
| F8 | Low | Performance | src/web/src/pages/GoogleDriveImportPage.svelte | The run is read twice when the page opens |

### Finding Details
**F1: a failed read of the run was dropped** (Medium / Bug), fixed in this batch
- `loadRun` kept only a 404 ("no run yet"); a 500 or a dropped connection left `run` empty, so the page showed
  "Choose what to copy" even when a run was under way. Start then fails with `import_state_conflict`, but the person
  never saw the run.
- Fix: any other failure sets `runError`, shown as "The Google Drive import could not be loaded." with Retry, in place
  of the run cards; a frame or a good read clears it. Test: `offers no Start while the run could not be read, and
  reads it again on Retry`.

**F2: a refused authorization address was silent** (Low / Bug), fixed in this batch
- When `POST …/connection` answered an address `isFollowableUrl` refuses, the button stopped spinning and nothing
  else happened. Fix: the account page's pattern (`LinkProvider.svelte`): a danger banner. Test: `does not follow an
  authorization address the app does not open, and says so`.

**F3: the form came back after a run started elsewhere** (Low / Bug), fixed in this batch
- `pageState` shows a run under way whatever `choosing` holds, but `choosing` stayed true, so when that run ended the
  page showed the form instead of the finish message. Fix: a frame of a run under way closes the form. Test: `drops
  the open form for a run started elsewhere, and ends on its finish message`.

**F4: a local named `state`** (Low / Bug), fixed in this batch
- With a top-level `const state`, Svelte 5 reads `$state(...)` in the same file as a subscription to that store
  (`store_rune_conflict`), and `svelte-check --fail-on-warnings` fails. Renamed `shown`.

**F5: whole Drive only** (Low / Spec-Gap), waits on decision D17
- 11 has no route that lists Drive folders, and the browser never holds the Google token (16 description, "Out: any
  token handling in JS"). How a person picks folders is decision D17 (open, `OPERATOR_TODO.md` D58; recommended: a
  route that lists one folder's subfolders and a picker like the move dialog, a task of its own). Until then the form
  copies the whole Drive and says so.

**F6: the space check after Start** (Low / Spec-Gap), accepted per decision D4
- The job checks the space when its plan is complete (D4: the size of a Drive is only known by listing it). The
  progress card shows "This needs X. You have Y free." as soon as the run is planned, from the REST run and from the
  frame (`free_bytes`, D18); a run that does not fit ends `failed` / `no_space` with the same two numbers.

**F7: no Settings section** (Low / Spec-Gap), accepted
- The nav has Files, Shared with me, Vault, Trash and Account; the Import item sits above Account, the person's own
  section, at `/imports/google-drive` (the address Google's callback uses, 11's `DRIVE_ROUTE`).

**F8: two reads at open** (Low / Performance), accepted
- The page reads the run at mount and again when the socket first becomes live (so a change between the two is not
  missed). One extra small GET per visit; no timer.

## Phases
1. Context: AZ-4726 outcome 1-5 and checks 1-3; contracts `google_drive_import.md` (rules 9-11) and `realtime.md`
   `DriveImport`; decisions D4, D17, D18.
2. Spec compliance: check 1 `view.test.ts` (every state of the list, plus a cancelled run and loading, with its
   actions) and the page tests per state (feature off, connect, reconnect, paused, done, disconnect); check 2 the page
   test `follows each pushed frame, and asks the server nothing more while time passes` (every timer function faked
   before render, 10 minutes passed: no request after the first load); check 3 `sends nothing when the person
   cancels, and one delete when they confirm`. Outcome 3's "the page can be closed" is a line on the cards; the copy is
   the server's job (AZ-4723).
3. Quality: the page logic is pure and tested in `view.ts`; the cards take props and send events; one call at a time
   (`busy`); an answer that left before the last frame is dropped (`frames` count), so a slow REST answer never
   overwrites a newer frame; files under 500 lines (page 258, its test 399, `view.ts` 262, `client.ts` 402).
4. Security: the authorization address is followed only after `isFollowableUrl`; the callback's `error` value maps to
   fixed texts and is never shown as given; skipped paths are text nodes; no token or Google data beyond the email
   reaches the page.
5. Performance: REST at open and after a reconnect only; progress from frames (about once a second while copying).
6. Cross-task: the REST run and the frame now carry the same skipped list and free space (D18); 03's announcement
   reads the list in the same transaction as the run.

## Verdict
PASS_WITH_WARNINGS: F1-F4 fixed with tests or by the rename; F5 waits on decision D17; F6-F8 (Low) accepted with
their reasons. The web tests are written but not run on this Mac (the batch report says why).
