# File browser: keyset paging, virtual list, create, rename, move, delete

**Task**: AZ-3938_file_browser
**Name**: File browser
**Description**: The folder page: server-cursor paging into a virtual list, breadcrumb navigation by folder id, list and photo-grid views, create folder, rename, move and delete with the server's answer shown in place
**Complexity**: 5 points
**Dependencies**: AZ-3935_spa_scaffold, AZ-3956_design_tokens_components, AZ-3950_playwright_web_harness, AZ-3707_tree_reader, AZ-3708_tree_folder_mutations, AZ-3829_tree_transfer_feed_handlers
**Component**: 16 web_app (Svelte SPA)
**Tracker**: AZ-3938
**Epic**: AZ-3632 (E-26)
**Ref**: E-26/c08

## Dependencies

### Document Dependencies
- `_docs/02_document/contracts/16_web_app/api_client.md` — client wrapper and error mapping, produced by E-26/c06.
- `_docs/02_document/contracts/16_web_app/transfer_service.md` — `download` called by the row action, produced by E-26/c09.

## Problem

Folders can hold 10,000 entries or more; the API pages them by cursor (AC-6) and the browser must not render them all. Folder state changes on other devices (AC-70), so the page must show the server's listing, never a client-side path cache. File names are untrusted input.

## Outcome

- Any folder size scrolls smoothly and shows every entry exactly once (mockup `ui_mockups/web-files.html`, states "Folder", "Photo grid", "Empty", "Loading").
- Create, rename, move and delete each make one server call and show the server's result or refusal in place.
- The page navigates by folder id and reflects moves made elsewhere on refresh.

## Scope

### Included
- Breadcrumb and folder navigation by node id; root from the API.
- Listing by the server cursor and page limit; a virtual list holding at most 200 rows in the DOM; list and photo-grid views (preference kept in `localStorage`, wrapped so blocked storage falls back to the default).
- Rows: thumbnail slot (filled by E-26/c15), name as text with ellipsis and the full name as tooltip, size, modified date, selection checkbox, row menu with Download (E-26/c12), Share link (E-26/c13), Rename, Move to, Delete.
- Create folder, rename, move (folder picker) and delete with inline confirmation; server refusals shown next to the item.
- Empty state (upload action and desktop app pointer) and loading skeleton.

### Excluded
- Upload controls and the transfers panel (E-26/c09), downloads (E-26/c12), the share dialog (E-26/c13), thumbnail states (E-26/c15), file preview (E-26/c17).
- "Select all" across pages: not offered (16 §7).

## Acceptance Criteria

**AC-1: Paged and complete (AC-6, IT-16-16, FT-P-09)**
Given a folder with 10,000 entries (DS-02)
When the user scrolls from the top to the end
Then every entry appears exactly once, at most 200 rows are in the DOM at any time, and each page request uses the cursor the server returned

**AC-2: Folder operations show the server result**
Given a folder
When the user creates folder "a", renames a file, moves it into "a" and deletes another file after confirming inline
Then each action makes one API call and the listing then shows the server's result; a refusal (name taken, `InvalidName`, gone) is shown next to the item and the listing is unchanged

**AC-3: Moves elsewhere appear on refresh (AC-70, IT-16-16)**
Given another client moves the open folder to another parent and renames a file in it
When the page refreshes
Then it shows the folder under its new parent with the new file name, opened by folder id, and no stale path or name remains

**AC-4: Untrusted names are text (ST-16-1 browse half)**
Given entries named `<img src=x onerror=alert(1)>`, `"><script>alert(1)</script>`, a name with a bidi override character and a 255-character name
When the folder is listed in Chromium, Firefox and WebKit
Then each renders as plain text, long names are truncated with the full name in the tooltip, and 0 scripts run

**AC-5: Selection stays within loaded rows (IT-16-16)**
Given a 10,000-entry folder with 300 rows loaded
When the user selects rows and opens the actions
Then actions apply only to the selected loaded rows and no control selects entries that are not loaded

**AC-6: View preference survives and degrades**
Given the user switches to the photo grid
When the page reloads, and in a second run with storage blocked
Then the grid is kept after reload; with storage blocked the page works and shows the list view

**AC-7: Empty and loading states**
Given an empty folder, and a listing that answers slowly
When each opens
Then the empty state shows its upload action and desktop app pointer, and while loading skeleton rows in the list's shape are shown

## Non-Functional Requirements

**Performance**
- At most 200 DOM rows for 10,000 entries (epic NFR); server answer at most 300 ms p95 is the server's (AC-6).

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Page merging by cursor with overlapping and empty pages | Each entry once, order kept |
| AC-1 | Virtual list window over 10,000 items | Rendered rows never above 200 |

## Blackbox Tests

Playwright against the real stack (harness E-26/c19a).

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-5 | DS-02 (10,000 entries) | IT-16-16 listing half; FT-P-09 | Each entry once; <= 200 rows; no cross-page select | AC-6 |
| AC-2 | Small folder | Create, rename, move, delete; refused rename | One call each; refusal in place | |
| AC-3 | Second client moves and renames | IT-16-16 move half; FT-N-42 contribution | New location and name on refresh | AC-70 |
| AC-4 | Hostile names (DS-17 names) | ST-16-1 browse half | Text only; 0 scripts | AC-47 |
| AC-6, AC-7 | Storage blocked; empty and slow folder | Preferences and states | Default view; empty state; skeleton | ST-16-2 |

## Constraints

- No client-side path cache; every navigation is by node id (16 §12, AC-70).
- Names are rendered only as text (no `{@html}`, lint rule from E-26/c06).

## Risks & Mitigation

**Risk 1: Scroll position jumps while pages load**
- *Risk*: the virtual list resizes as pages arrive.
- *Mitigation*: fixed row height (52 px, DESIGN §5) and placeholder rows for pages not yet loaded.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The mockup offers sorting by Modified and Size and puts folders first, but the listing pages by name key only; order across pages for other keys is undefined | E-13 and E-21 owners | open | Medium |
| The folder summary line (counts and total size) and the "Shared" chip on rows have no field in the listing | E-13 and E-16 owners | open | Low |

## Status (batch 149, 2026-11-30)

Gap analysis against the MVP web app, then only the missing parts built (worker of batch 149; tests not run by the worker, the parent runs vitest and the `web` Playwright profile after the join).

| AC / scope item | Existed before | Built now |
|---|---|---|
| Navigation by folder id, root from the API, breadcrumb (AC-3) | `src/lib/files/folder.svelte.ts:40` (`open` reads the folder and its ancestors by id every visit), `pages/files/Breadcrumb.svelte`, `FilesPage.test.ts` "opens a folder by its id" | Browser leg `files-browse.spec.ts` "IT-16-16 move half" |
| Cursor paging, merge by node id (AC-1) | `folder.svelte.ts:101` (`loadMore` by the server's `next`, de-duplicated by node id) behind a "Load more" button, all loaded rows in the DOM | Virtual list (`pages/files/virtualWindow.ts`, `viewport.svelte.ts`, `FileList.svelte`, `FileGrid.svelte`): fixed 52 px rows, at most 200 rows, spacer rows by height attribute (no style attribute, AZ-3956), placeholder rows for the next page, the next page asked for by scrolling; "Load more" replaced by a "Try again" after a failed page. Unit: `virtualWindow.test.ts`, `paging.test.ts` (overlapping, empty and failed pages), `FilesPage.test.ts` scroll paging. Browser: `files-browse.spec.ts` "IT-16-16 listing half" with 10,000 entries |
| List and photo-grid views, preference with blocked storage (AC-6) | `src/lib/files/prefs.svelte.ts:9` (try/catch, list by default), `FilesPage.test.ts` view tests | Grid virtualised by lines of tiles; browser leg `files-browse.spec.ts` "AC-6" |
| Rows: thumbnail slot, name as text with ellipsis and tooltip, size, modified date (AC-4) | `FileList.svelte`, `NameLink.svelte:18` (`title`, `truncate`), `Thumb.svelte` | Hostile-name unit test extended (255 characters, tooltip, truncation); browser leg `files-browse.spec.ts` "ST-16-1 browse half @webkit" |
| Selection checkbox; actions only on loaded rows (AC-5) | none | `pages/files/selection.svelte.ts`, `SelectionBar.svelte` (Move to…, Delete with inline confirmation, Clear); no "select all". Unit: `FilesPage.edits.test.ts` "selection of loaded rows"; browser: IT-16-16 listing half, second part |
| Row menu: Download, Share link, Rename, Move to, Delete | Inline icon buttons (plain download link, checked download, share, delete) in `RowActions.svelte` | `RowActions.svelte` is now the mockup's row menu (keyboard: arrows, Home/End, Escape back to the button); Download calls `transfer.download` (the wiring AZ-3942 left to this task) |
| Create folder (AC-2) | `NewFolderForm.svelte`, `folder.svelte.ts:158`, unit tests | Browser leg `files-edits.spec.ts` |
| Rename, move with a folder picker (AC-2) | none (no `patchNode` in the API client) | `FolderStore.renameNode` / `moveNode` (one `PATCH /nodes/{id}`, `api.patchNode` added by the parent), `RenameDialog.svelte`, `MoveDialog.svelte` (picker by folder id, folders being moved are not targets); refusals in words (`refusals.svelte.ts`) |
| Delete with inline confirmation, refusal next to the item (AC-2) | `RowActions.svelte` + `folder.svelte.ts:166`, unit tests | Confirmation inside the row menu; refusals kept per node id outside the virtual rows and shown under the name |
| Empty state and loading skeleton (AC-7) | `FilesPage.svelte` empty state and a 4-bar skeleton, unit tests | Skeleton rows in the list's shape (`SkeletonRow.svelte`, 52 px); browser leg `files-browse.spec.ts` "AC-7" |

Findings:
- The server refuses bidi control characters in names (`src/shared/names/src/name.rs`, `BidiControl`), so AC-4's bidi-override entry cannot exist on the real stack. The browser leg asserts that the server refuses it (422); rendering of such a name stays covered by the unit test against the fake tree.
- The empty state's "Get the desktop app" link of the mockup has no target URL anywhere in the docs; the pointer stays as text until one exists.
- The photo grid has no selection checkboxes (the mockup draws none); selection is a list-view feature.
- Folder summary line and the "Shared" chip: still no field (flagged concern above, unchanged).

Review fixes by the parent (batch 149 review F1-F5): paging runs under a token raised by every open and every reload
that lands, so a page answer for a replaced listing is dropped and `loadingMore` never sticks (`folder.svelte.ts`;
proving cases in `paging.test.ts`); the row menu's Share, Rename and Move dialogs are drawn at page level
(`rowDialog.svelte.ts`, `RowDialogs.svelte`), so a row scrolling out of the rendered window no longer closes them
(`RowDialogs.test.ts`); IT-16-16's cursor chain counts the realtime Hello reload of the first page. ST-16-1 lists
`"><svg onload=alert(1)>` and checks that the server refuses `"><script>alert(1)</script>` (422: names may not hold
`/`), as it does the bidi name.
