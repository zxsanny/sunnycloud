# Code Review Report
**Batch**: AZ-4678 | **Date**: 2026-12-17 | **Verdict**: PASS

## Findings

| # | Severity | Category | Location | Finding | Outcome |
|---|----------|----------|----------|---------|---------|
| 1 | Medium | Bug | `lib/files/folder.svelte.ts` | A change that was pushed while the listing was being read again could be overwritten by the older answer. A shared folder reads its listing right after the server starts to follow it, so this would have been seen there first; the own folders had it too | fixed: such changes are applied again after the answer |
| 2 | Low | Spec-Gap | `SharedWithMe.test.ts` | The test "a viewer cannot drop files" gave the file in a form that the page does not read, so it could not fail | fixed, and shown to fail without the rule |
| 3 | Low | Style | `pages/files/Breadcrumb.svelte` | On a phone the name of the open folder shrank to one letter in a deep path. Seen in a real browser | fixed: the path wraps below 640 px |
| 4 | Low | Maintainability | `lib/realtime/frames.test.ts` | 515 lines | split |

## Checked
- **Which tree a call goes to**: `api.received(shareId)` builds every call from the paths of the own tree. The type of a path is accepted
  only when the server has the same path below `/received-shares/{share_id}`, so a missing twin is a compile error.
- **Nothing of the own account mixes in**: changes of the own account are dropped while a shared folder is open, and frames of another
  shared folder never reach the page.
- **No gap between reading and following**: the listing is read after each `SharedOpened`, also after a reconnect.
- **After the end**: the rows, the open picture and the path go; the page shows no name of the folder any more. A 404 is told as "not
  available any more", because the server does not tell an ended share from a moved folder.
- **Access**: what a viewer is offered comes from the role in the list. The server decides in every case.
- **Names** of people and files are text, never markup. The share id is encoded in every address.
- **Simplicity**: one page was added. A shared folder uses the same page, store, viewer and downloads as the own files.

## Not changed
- The small video badge is cut off in the 40 px pictures of a list. Older than this batch, in the own files as well.
