# Acceptance criteria: admin folder import (loop 9)

Inherits the project ACs for uploads and commits (encryption, quota, revisions); this file adds the import's own.

| id | criterion | target |
|----|-----------|--------|
| IMP-1 | Every regular file under the source is accounted for in the run's result as imported, already there, or skipped with a reason | 100 % of files; imported + already there + skipped = files found |
| IMP-2 | A re-run over an unchanged source and unchanged target writes nothing | 0 files uploaded, 0 bytes written, every file "already there" |
| IMP-3 | A file at the same path with a different size or modification time is uploaded as a new revision of that file | 1 new revision per changed file, 0 new nodes |
| IMP-4 | The space check refuses a run whose new bytes exceed the person's free space before any byte is written | 0 bytes written, exit code non-zero, message names needed and free bytes |
| IMP-5 | A symbolic link, a refused name, an unreadable file and a file/folder clash are each skipped with their reason and the run goes on | 4 of 4 reasons listed; the other files imported |
| IMP-6 | A target folder inside a vault is refused before anything is written | exit code non-zero (usage), 0 bytes written |
| IMP-7 | While it runs, progress is printed | at least one line every 10 s: files and bytes done of the total |
| IMP-8 | Imported files keep the source modification time | `client_mtime` equals the source mtime to the second |
