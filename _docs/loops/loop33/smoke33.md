# Loop 33 smoke — small files download faster

Host: a throwaway GitHub runner (run 51388635164) with the release server, PostgreSQL, Caddy and the release daemon of ca195d1d. Not
zxstation: it went down today seconds after a load test began (`_docs/gotchas/load-tests-run-on-a-github-runner.md`).

## Agent walk
- [x] PASS A new device gets 2,000 files in 9.89 s (31.48 s before), every hash right
- [x] PASS The daemon is killed at 317 and at 1,129 files with 32 and 31 half-done: nothing broken under a real name, all 2,000 right in the end, no temp file left
- [x] PASS An edit, a delete and 100 new files reach the other computer, both ways
- [x] PASS A file made during the download is kept as a conflict copy beside the server's

## For the operator
Nothing.
Not walked: Windows and macOS with a real server (the unit tests ran on Linux; CI has no such smoke).
