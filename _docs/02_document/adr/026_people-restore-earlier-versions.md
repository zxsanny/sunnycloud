# ADR-026: People see and restore the earlier versions of a file

- **Status**: Accepted
- **Date**: 2026-12-24
- **Deciders**: the project owner
- **Supersedes**: "no version history" of ADR-005; everything else of ADR-005 stands

## Context
A replaced content has always been kept for the retention time (30 days), but only the operator could bring it back. People who work together need that without the operator. Several people editing one open file (ADR-025) make unwanted changes more likely.

## Decision
- An **earlier version** is a superseded revision whose content still waits in `blob_gc` with a due time ahead. There is no other table, no second clock and no limit per file. `retention` sets the time for deleted files and earlier versions alike.
- **Restoring** makes the revision current again and puts the one it replaced into the queue, for the full retention time. It is an ordinary change for the feed, so every device receives it. It is not a commit: no conflict copy, and no upload.
- Earlier versions count against nobody's quota. A restore takes only what the file grows by, and is refused when that does not fit.
- The owner and the people who may **edit** the file see, download and restore, also versions from before they were invited. People who may only view get the current version (D75).
- While anybody has the file open in the editor, a restore is refused (409 `file_in_use`): the room would save over it or end as a conflict copy.
- Nothing in a vault: no client replaces a file there, so there is no earlier version (D76).

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| A version store with rules per file | A table and promises to keep, for a need nobody has yet |
| Restore by a new commit of the old content | Copies the content and pays for its bytes twice |
| Restore ends the room of an open file | Takes the page away from people who are typing |

## Consequences
- An editor can read what the owner removed in the last 30 days. Who must not, gets "Can view".
- Retention 0 means no earlier versions, as it means no trash.
- A version saved by a member whose account was deleted since is shown as the owner's.
- The list says who saved a version, not who restored it.
- A person who only looks at an open file also holds a restore back.
