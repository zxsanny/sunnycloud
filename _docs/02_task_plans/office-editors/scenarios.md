# Scenarios: office-editors

Source of rows: `intake`. Status: confirmed / out-of-scope / deferred.

| id | scenario | status | behavior (confirmed) | AC ref | source |
|----|----------|--------|----------------------|--------|--------|
| S1 | A person double clicks their own `.docx` or `.xlsx` | confirmed | It opens in the editor with the look of the app; Save stores a new revision of the same file | pending | intake |
| S2 | They change one word or cell in a file with charts, comments, pictures or macros | confirmed | Everything they did not touch is still in the saved file | pending | intake |
| S3 | The file changed elsewhere while it was open | confirmed | As for text today: saved, the other content kept as a conflict copy, a notice says so | AZ-4767 AC-2 | intake |
| S4 | The network drops or the server refuses during a save | confirmed | The edits stay in the editor, the error is shown, Save can be tried again | pending | intake |
| S5 | The person closes the editor or the tab with unsaved changes | confirmed | Asked first, as for text today | AZ-4769 AC-6 | intake |
| S6 | The file is damaged, has a password, or is not what its name says | confirmed | Not opened; the dialog says why and offers the download; nothing is written | pending | intake |
| S7 | The file is above the size limit of the editor | confirmed | Not opened; the dialog names the limit and offers the download | pending | intake |
| S8 | An edited file is larger than 2 MiB | confirmed | It is saved through the large upload with the same conflict rule | pending | intake |
| S9 | A person who may only view a shared file | confirmed | As for text today: no editor, the download stays | AC-85 | intake |
| S10 | A crafted file (zip bomb, links to other hosts, script in a field) | confirmed | No script runs, no other host is asked, the page stays usable or the file is refused | pending | intake |
| S11 | The editor code cannot be loaded (offline, a new release was deployed) | confirmed | The dialog says so and offers the download | pending | intake |
| S12 | Old formats `.doc`, `.xls`, `.odt`, `.ods` | out-of-scope | Download only, as today | - | intake |
| S13 | Several people have the same `.docx`, `.xlsx` or text file open and edit it | confirmed | They work on one live document and see each other's changes; nobody's edit is lost. Wanted by the owner 2026-12-23; `acceptance_criteria.md:131` still lists it as out of scope and has to change | AZ-4766 AC-1, AZ-4768 AC-1; Excel and Word: after AZ-4764 | owner |

## Not walked

- Vault files (end-to-end encrypted; text files there are not editable either)
- Creating a new empty document
- The phone and desktop apps
