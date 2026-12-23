# Expected results: admin folder import

| # | input | expected |
|---|-------|----------|
| 1 | source `a/x.txt` (3 B), `b/` (empty), target empty, free 1 GB | imported 1, folders created 2 (`a`, `b`), skipped 0 |
| 2 | the same run again | imported 0, already there 1, bytes written 0 |
| 3 | `a/x.txt` changed to 5 B | imported 1 as a new revision of the same node |
| 4 | source 2 GB, free 1 GB | refused before writing: "needs 2.0 GB, 1.0 GB free" |
| 5 | `l -> /etc`, `bad\u0000name`, unreadable `u.txt`, source file `c` where target has folder `c` | 4 skipped, each with its reason |
| 6 | `--into "Vault/x"` where `Vault` is a vault root | refused, usage error |
