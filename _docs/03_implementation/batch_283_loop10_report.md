# Batch Report

**Batch**: 283
**Tasks**: AZ-4726_google_drive_web_page (the Google Drive import page: connect, choose, follow, finish, disconnect)
**Date**: 2026-12-20

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4726_google_drive_web_page | Done for the whole Drive (contracts `18c79b52`, server `75448e44`, page in this batch); the folder choice waits on decision D17 | 3 + 19 + 20 files | 27 view tests, 14 page tests, 1 route row (web, not run here); the D18 Rust tests | 4 fixed in review, 4 Low accepted or waiting |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_283_loop10_review.md](reviews/batch_283_loop10_review.md): F1 (Medium, a failed read of the run was
dropped and the page offered Start) and F2-F4 (Low) fixed in this batch with tests; F5 (whole Drive only) waits on
decision D17; F6 (the space check after Start, decision D4), F7 (no Settings section) and F8 (two reads at open)
accepted.

## Test Suite

- D18 on the final code (`75448e44` plus the boxed `Acted::Done`): `cargo test -p contracts` all passed;
  `-p sunnycloud-sync-feed -- drive_progress` 1 passed; `-p sunnycloud-transfer -- drive` 39 unit and 22 on
  PostgreSQL passed (an announcement carries the free space and the skipped files; the settled run's `first_skipped`
  equals the announcement's); `-p sunnycloud-http-api -- google_drive realtime matrices drive_frames` 29 unit and 68
  integration passed (the run body lists `first_skipped`; the two vectors carry 1.2 TB free).
- The web tests are written and formatted but **not run**: `view.test.ts` (each state's actions, the texts),
  `GoogleDriveImportPage.test.ts` (feature off; connect and reconnect follow Google's address; a refused address; the
  callback notice; a failed run read and Retry; the start body; progress only from frames with every timer faked and
  10 minutes passed; a run started elsewhere; paused actions and resume; done with the skipped list and the switch off;
  disconnect asks and deletes once), the route row, and the decoder tests of `75448e44`. This Mac's bun 1.3.14 cannot
  read the bun 1.4.5 lockfile (gotcha `mac-bun-too-old-for-the-lockfile.md`), and a second install of the web packages
  outside `src/web` is a side environment that needs the owner's yes.

CI-parity: PARTIAL (macOS). Run: `cargo fmt --all --check` PASS; clippy of the changed crates with `--all-targets
-D warnings` (and the macOS-only allow) PASS after boxing `Acted::Done` (`large_enum_variant`: `DriveRun` grew to 216
bytes); the OpenAPI snapshot is the server's `openapi_diff print`, byte for byte, and `schema.d.ts` was regenerated
from it with the pinned openapi-typescript 7.13.0 and TypeScript 5.9.3 (run by the project's `gen-api.mjs` from a
scratch folder); every changed TypeScript and Svelte file passes the pinned prettier 3.9.10 with prettier-plugin-svelte
4.1.1 and the project's options (checked first on committed files, which pass unchanged). Not run: the web job
(eslint, svelte-check, vitest, the light browser specs) and the Linux legs. `dev` is not pushed until they are green.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | How a person picks Drive folders: 11 has no folder-listing route, and the browser never holds the token | AZ-4726 outcome 2 | Decision D17, open (`OPERATOR_TODO.md` D58); recommended A, a route listing one folder's subfolders plus a picker, a task of its own; an independent check reached A too. Until then: whole Drive | unclear |
| 2 | The page's first load shows no skipped files and no space check: only the frames had them | AZ-4726 outcomes 2, 3 | D18: `DriveRun.first_skipped` in REST, `free_bytes` in the frame (`present` bit 1) | clear |
| 3 | "The space check result before Start" | AZ-4726 outcome 2 | Shown seconds after Start, once planned (D4: the size is only known by listing); a run that does not fit ends `no_space` with both numbers | clear |
| 4 | A chosen folder Google no longer has | contract rule 3 | Dropped silently from the plan today (`listing.rs`); matters once D17 lands: the folder task should report it as skipped | unclear |
| 5 | A REST answer that arrives after a newer frame | contract rule 11 (each frame is the whole picture) | Dropped: the page counts frames and keeps a REST answer only when no frame came while it was on its way | clear |
| 6 | "Settings → Import" | AZ-4726 title | No Settings section exists; the Import item sits above Account (review F7) | clear |
| 7 | A run started in another tab while the form is open | AZ-4726 outcome 3 | Its frame replaces the form, which stays closed when it ends (review F3) | clear |
| 8 | The web legs on this Mac | CI-parity gate | Not run (bun 1.3.14); CI's web job is the gate before `dev` is pushed | unclear |

## Commit

`[AZ-4726] Web: the Google Drive import page`. Body: one line + `Loop: 10`.

## Next: AZ-4726 to In Testing; then the loop's checks (feature-assess, run-tests, docs, security) and its close.
