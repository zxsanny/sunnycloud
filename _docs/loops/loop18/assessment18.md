# Feature assessment — loop 18

loop: 18
feature: files-move-to-lent-space
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-22
**Verdict**: COMPLETE — 20 covered / 3 out-of-scope / 0 gap-clear / 0 gap-unclear

M1 to M15 are covered; scenario and tests are one table in `_docs/02_document/tests/traceability-matrix.md` (§ Files that live only
on lent computers). What came up while building:

| id | scenario | status | evidence |
|----|----------|--------|----------|
| E1 | The server only believes to have a file (older database, replaced disk) while its copies are about to go | covered | `lent/last_copies.rs`; found by the independent review |
| E2 | Files must come back and the main disk is full | covered | they wait with their computers, the smallest first; `lent/last_copies.rs` |
| E3 | A computer answers, but slowly on purpose | covered | `reading/tests.rs`; checks take turns |
| E4 | One person with two computers | covered | they count as one person, and neither can answer for the other; `lent/last_copies.rs` |
| E5 | The person who downloads is told where the file is | covered | `web/src/lib/files/offline.test.ts` |
| E6 | Two people agree to pretend | out-of-scope | no question can tell; both see only encrypted bytes |
| E7 | The person chooses which files may leave | out-of-scope | D2: the largest old files, nothing to configure |
| E8 | Three copies | out-of-scope | D66: two copies of two people |
