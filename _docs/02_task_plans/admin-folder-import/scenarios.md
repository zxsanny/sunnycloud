# Scenarios: admin folder import (loop 9)

| # | actor / trigger / state | proposed behaviour | status | AC |
|---|---|---|---|---|
| 1 | first run, empty target | all files and folders created | confirmed | IMP-1 |
| 2 | repeat run, nothing changed | nothing written, all "already there" | confirmed | IMP-2 |
| 3 | source file changed | new revision of the same file | confirmed | IMP-3 |
| 4 | not enough space | refused before any write | confirmed | IMP-4 |
| 5 | link, bad name, unreadable, file/folder clash, case clash | skipped with reason, run goes on | confirmed | IMP-5 |
| 6 | target inside a vault | refused before any write | confirmed | IMP-6 |
| 7 | run interrupted (Ctrl-C, crash) | files committed so far stay; re-run continues (the partly sent file resumes its session) | confirmed | IMP-2 |
| 8 | the person's devices upload at the same time | both go through the same commit; a name taken meanwhile is a clash, skipped with reason | confirmed | IMP-5 |
