---
kind: queue-item
order: 550
source: operator, chat 2026-12-19 ("people give access to their Google Drive and sunnycloud imports from it, and it syncs automatically")
origin: operator
severity: medium
depends_on: [admin-folder-import]
status: done
tracker: AZ-4721
decomposed_into: [AZ-4722, AZ-4723, AZ-4724, AZ-4725, AZ-4726, AZ-4731, AZ-4732]
created: 2026-12-19
---
# A person connects Google Drive once; their files come over and keep coming

## Problem
People who move from Google Drive to sunnycloud have to download everything and upload it again by hand. The owner wants
"authorise once and that's it": the server reads their Drive, copies it in, and copies new and changed files as they
appear. Google has no way around its own rules for this: reading a whole Drive is a "restricted" permission. Without
Google's review the app shows a "Google hasn't verified this app" screen and serves at most 100 people; public use
needs the review plus a yearly paid security assessment. Using another app's client ID, or one shared secret in place of
a reviewed app, breaks Google's terms, and Google can shut that ID off for every user at once.

## Outcome
In the web app, Settings → Import → Google Drive:
1. **Connect**: Google's sign-in, read-only access, back to "Connected as name@gmail.com".
2. **Choose**: the whole Drive or chosen folders; files shared with them (off by default); where it goes (default a new
   folder "Google Drive"). Docs, Sheets and Slides arrive as Word, Excel and PowerPoint files. A space check before it
   starts: "This needs 398 GB. You have 1.2 TB free."
3. **While it runs** (on the server; the browser can be closed): a progress card with files and bytes done of the total
   and the time left, sent over the realtime channel; Pause, Resume, Cancel; files appear as they land; a "Skipped" list
   with a reason each (a Google Form cannot be exported, the owner does not allow downloads).
4. **Done**: "Google Drive import finished: 60,950 files, 397 GB. 50 skipped (see list)." "Keep in sync" (on by
   default): new and changed files in Drive appear within about a minute. A file deleted in Drive is not deleted here.
   **Disconnect** stops it and revokes the access at Google; copied files stay.

## Code sections
The ingest core of `admin-folder-import` (same plan, same ports: 03 transfer, 02 `TreeCommit`, 07a quota, 08 media jobs),
a Google Drive source (Drive API v3: files.list, files.get with `alt=media`, files.export for Google formats, the Changes
API for keep in sync), the person's Google token kept encrypted by 04's master key, a background job per connected
account, realtime frames for the progress card (`realtime.md`, `src/web/src/lib/realtime/frames.ts`), the web Settings
page, 11 http_api routes under `/api/v1/…` for connect, choose, pause, resume, cancel, disconnect.

## Acceptance checks
Unit tests of the core logic only (owner, 2026-12-02): the plan from a Drive listing (new, changed, already there,
skipped with its reason, the export format of each Google type), the change list turned into the next steps (a new file,
a changed file, a deletion kept), and the space check. The Google API itself is not tested here.

## Needs
- **Operator:** a Google Cloud project with the Drive API on, an OAuth client of type "Web application" with rig's
  return address, the consent screen published (unreviewed is enough for under 100 people). The client ID and secret go
  into rig's secrets, never into git (see `replace-published-mvp-secrets.md`).
- **Decision before public use:** go through Google's review and security assessment, or stay under 100 people.

## Constraints
- Too large for one task: decompose into the Google source and token, the background job with pause and resume, the
  realtime progress frame, and the web page. Its new background job is named in the plan (`coderule.md`, simplicity).
- One-way only: an edit in sunnycloud never changes Google Drive. Deletions in Drive are not copied until sunnycloud
  has a trash (`file-history-and-trash`).
- Never into a vault.
- The web page never asks the server "anything changed?" on a timer: progress comes as realtime frames. The server asking
  Google for changes is server-to-Google, not server-to-client, and is allowed.
- Read-only scope at Google; the token is deleted at disconnect.
