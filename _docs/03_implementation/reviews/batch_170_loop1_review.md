# Review, batch 170, loop 1: AZ-4530 Data servers tab

**Verdict**: PASS (two points recorded as backlog; the web checks were run again by the parent)

| finding | severity | outcome |
|---------|----------|---------|
| The list carries only confirmed key ids, so the page cannot tell which master key is waiting for data servers; the admin types the key id | nit (Spec gap) | moved: backlog `data-server-gate-waiting-key-id.md` (a small route or field) |
| Live updates of state and last contact through the realtime channel are not built: the channel has no admin or data server frame, and the project forbids a timer or "changed, read again" signal | nit (Spec gap) | moved: backlog `data-server-live-status-push.md`; a comment at the one list read says so |

Checked and found sound:

- The join code is held in component state only: shown once with its expiry and a copy button, gone on Close, on
  leaving the tab and on a re-render; tests assert `localStorage`, `sessionStorage`, the URL and the console never see it.
- A refused name (422 `invalid_name`) shows as a form error; every route error is shown with the section error, none is swallowed.
- Revoke and rotate each sit behind a confirmation that says what happens, call the route once and re-read the list once
  after the admin's own action; no action on a revoked row, no rotate before the server has joined.
- The override of the key gate sends nothing before the admin confirms a warning that names the servers and says they
  will count new files as "waiting for key".
- The tab is admin only (a non-admin gets the not-found page before any tab; the shell link is admin only).
- The generated client, the OpenAPI snapshot, `package.json` and `bun.lock` are untouched; no new dependency.
- Parent run: `bun run lint` clean, `svelte-check` 0 errors, `bun run test` 86 files and 1105 tests passed.

Public repository: added lines scanned for addresses and secrets before the commit.
