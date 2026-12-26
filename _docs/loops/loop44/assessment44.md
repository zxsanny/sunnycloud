# Feature assessment — loop 44

loop: 44
feature: live data server status (AZ-4554), folder import (AZ-4718)
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | AZ-4554, AC-1 to AC-10 | covered | the table in `batch_AZ-4554_loop7_report.md`; code read again |
| 2 | A REST answer and a pushed row cross each other | covered | `mergePushed`; when the pushed row is the older one, the next look (5 s) sends the newer one, because it differs from what was sent |
| 3 | AZ-4718, points 1 to 5 of `batch_275_loop9_report.md` § Discovered | covered | all marked clear there; the code agrees |
| 4 | The source changes between the walk and the read | covered now | size: `write.rs`; a link, folder or pipe in the file's place: `import_source/tests.rs` |
| 5 | A re-run close to the space limit after an interrupted run | covered | refused until the old session expires; contract rule 3 |
