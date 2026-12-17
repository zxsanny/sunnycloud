# Code Review Report
**Batch**: AZ-4679 | **Date**: 2026-12-17 | **Verdict**: PASS

## Findings

| # | Severity | Category | Location | Finding | Outcome |
|---|----------|----------|----------|---------|---------|
| 1 | Medium | Security | `pages/FilesPage.svelte` (`resumeStopped`) | Files picked for all stopped uploads were matched by name only. A private file with the name of an upload into a shared folder was sent there from the start | owner 2026-12-17 (D7): only the same file goes on. Fixed, with tests |
| 2 | Medium | Security | `pages/FilesPage.svelte` (`uploadDropped`) | A dropped folder went to the folder that was open when it had been read, which could be a shared one | owner 2026-12-17 (D8): the target is taken at the drop. Fixed, with a test |
| 3 | Low | Bug | `lib/transfer/{queue.svelte,saves}.ts` | The full storage of a folder's owner was also told as the member's own ("Delete files ...") | fixed: only the row says it |
| 4 | Low | Bug | `pages/files/RowDialogs.svelte` | Rename and move dialogs stayed open over a share that had ended | fixed |
| 5 | Low | Bug | `pages/files/share/PeopleSection.svelte` (batch 240) | When the answer to a change of access was lost, the field showed the old access although the new one was stored | fixed: it shows what the server holds |
| 6 | Low | Bug | `lib/transfer/downloads.svelte.ts` (batch 241) | An old version of a shared file would be asked for at the person's own address. No page does this yet | fixed |

Findings 1 to 6 come from an independent security reader, who read batches 240 to 242. 1 and 2 were asked before they were changed.

## Checked
- **One tree per request**: the share id travels with the job, through the Worker and the resume record. Every call is built by one
  function (`treeOf`). A commit never holds files of two shares.
- **Where a file goes** is fixed when the person picks or drops it, and does not follow the page.
- **A lost or lowered access**: a 403 or 404 to a whole request ends the selection with "You can no longer change files here." Unsaved text
  stays in the editor.
- **What is offered** comes from the role in the list of shares. The server decides in every case.
- **The move dialog in a share** starts at the shared folder and asks the server for nothing above it.
- **Who will see it**: access comes from every folder of the path, as on the server. "Move here" waits for the answer. An unknown path or a
  failed answer is told, never passed over.
- **Simplicity**: one new file, `folderPeople.ts`. Everything else extends the upload queue, the folder store and the dialogs that exist.

## Not changed
- The row of a stopped upload says "a folder shared with you", not which one: the record holds no folder name.
- The page that is open learns of a lowered role from a refused change, not from an upload that was refused.
