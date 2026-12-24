# Feature assessment — loop 35

loop: 35
feature: files-over-50-gib
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-24
**Implement pass**: `_docs/03_implementation/batch_AZ-4791_loop35_report.md`
**Verdict**: COMPLETE — 7 covered / 3 out-of-scope / 0 gap-clear / 0 gap-unclear

Tests: T = `03_transfer/tests/transfer/`, L = `11_http_api/tests/it/limits/`, R = `11_http_api/tests/it/datapath/registry.rs`, W = smoke walk.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | Send a file of up to 500 GiB | covered | limits: T, R, W; no real file above 125 GiB was sent (AC-6) |
| S2 | A larger file is refused before it is sent | covered | T, W |
| S3 | Go on after a lost connection or a server crash | covered | T, W |
| S4 | Finish it, own file or in a share | covered | R, W |
| S5 | Several people finish large files at once | covered | L, W |
| S6 | An operator sets a size that cannot be finished | covered | T |
| D1 | Uploads that are open while the server is updated | covered | migration run up, down and up on a copy |
| D2 | Files above 580 GiB | out-of-scope | needs a finishing request in parts |
| D3 | Faster download of one large file | out-of-scope | `backlog/large-file-download-speed.md` |
| D4 | Large files in a vault | out-of-scope | the vault has its own limit of 100 MiB |
