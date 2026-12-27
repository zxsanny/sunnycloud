# ADR-025: An open file edited by several people is one writer on the server

- **Status**: Accepted
- **Date**: 2026-12-23
- **Deciders**: the project owner
- **Supersedes**: the line "Real-time collaborative editing is out of scope" of ADR-005; everything else of ADR-005 stands

## Context
The owner wants several people to edit one text, Excel or Word file at once, "like google" (2026-12-23). ADR-005 has one rule for races between whole files: the later commit wins and the stale one is kept as a conflict copy. That rule cannot merge edits inside a file.

## Decision
- Each open file has one **room** in the API process (ADR-002: there is one). The browser holds a live copy and shows typing at once; the room merges the edits of everybody and is the only one that saves them.
- For the tree a room is **one writer with one base revision**. It saves an ordinary revision through the upload and commit services, in the name of the person who edited last. Uploads of whole files keep ADR-005, also against a room: a file changed outside meanwhile is kept as a conflict copy.
- An edit is confirmed only after it is in the **journal**: rows in PostgreSQL, sealed with the installation's master key. A stop of the server loses unconfirmed edits only, and the browser still has those.
- A room has an id. A copy from another room is never merged, because both hold the whole text and it would appear twice. Edits left over from an ended room are saved as a conflict copy.
- Text is merged as a CRDT (`yrs`). Excel and Word files are parsed only in a separate process without network or credentials (the model of ADR-009). Files in a vault are never opened in a room on the server, which cannot read them.
- **A workbook or a Word document in a vault is edited on the page alone** (owner, 2026-12-27; AZ-4937). A room inside the page speaks the same protocol to the same editors, for one person; what it saves is encrypted first and stored as the next version on its base revision, so ADR-005 decides races. Edits that are not saved exist only on that page, which asks before it is left. Refused: sending the readable file to the server for the time of the edit, because the promise of the vault would end there.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| The browser saves, as the text editor did | With several people nobody's browser is the right one, and the last to close would decide |
| All editing on the server, pictures of the page to the browser | Typing waits for the network; the owner chose a live copy in the browser |
| Journal in files on the data disk | Needs its own durability, clean-up and access rules; PostgreSQL has them |

## Consequences
- The merged content of an open file is in the memory of the API process, and sealed in the database until the room ends.
- A second API process would need rooms bound to one of them. There is none today (ADR-002).
- Many small saves make many superseded revisions, which hold disk for the retention time. The quiet period limits them.
