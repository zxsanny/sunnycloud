# Basic text editing in the web app

Owner, 2026-12-14: "add support for text editing - on the basic level. Text types like .txt, .log, and so on should
be opened within text editor". Today the web app only downloads such a file.

The server already accepts an edit: a commit with `base_revision` makes a new revision of the same file, and a stale
base keeps the other content as a conflict copy (`contracts/03_transfer/commit_service.md`). So this is web-app work.

## Code sections / UI locations for this loop

"Text types like .txt, .log, and so on should be opened within text editor": opening a file in the web app's Files page.

## Expected input and output

| Input | Expected |
|-------|----------|
| Click `notes.txt` (UTF-8, CRLF) | An editor with the text; Save stores a new revision with CRLF kept |
| Click `app.log` of 3 MiB | Not opened; the dialog says it is too large and offers the download |
| Click `photo.txt` that is binary | Not opened; the dialog says it is not plain text and offers the download |
| Save after another client changed the file | Saved; the other version kept as a conflict copy; the editor says so |

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Version history is out of scope, so a user cannot get back the text a save replaced | Same as uploading over a file; owner | accepted-risk | Low |
