# Security Audit Report — Files that live only on lent computers (loop 18)

**Date**: 2026-12-22
**Scope**: the diff of AZ-4746 to AZ-4752: files that leave the main server, the long-lived reading connection, reading and relaying
from computers of members, the erase rules, the larger shared space, the pages. Planned as `full`. An independent agent reviewed it for
loss and disclosure (`_docs/03_implementation/reviews/batch_293_loop18_review.md`); its critical, high and medium findings are fixed.
**Verdict**: PASS_WITH_WARNINGS

| Severity | Open |
|----------|------|
| Critical | 0 |
| High     | 0 |
| Medium   | 0 |
| Low      | 3 (accepted) |

## OWASP Top 10 Assessment

| Category | Status | Evidence |
|----------|--------|----------|
| Broken Access Control | PASS | the connection belongs to the computer of its token; the server asks, the computer can only answer what was asked; who may open a file is decided before 04 looks for it, as for every file |
| Cryptographic Failures | PASS | the main server opens every chunk with the file's own key before one byte is released, also for a data server; computers get ciphertext, random ids, offsets and lengths |
| Injection | PASS | constant SQL with bound values; the frames have a fixed layout and are parsed by length |
| Insecure Design | F1, F2, F3 Low | proofs are bound to one move, one computer and one question; nothing is handed out while a file is being proven; the last copies are kept until the file is back |
| Security Misconfiguration | PASS | no port is opened on a lent computer; the connection goes out through https |
| Vulnerable Components | PASS | no new third-party version |
| Identification and Authentication Failures | PASS | the route takes the computer's token only; every other credential gets the one 403 |
| Software and Data Integrity Failures | PASS | a wrong chunk ends the copy's proof and is asked from the other computer; a returned file is installed only after the full check |
| Security Logging and Monitoring Failures | PASS | wrong copies, files wanted back, files that do not fit and absent files are logged, without names |
| SSRF | PASS | the server calls no lent computer |

## Denial of service by a lent computer

At most 8 open requests, 4 MiB each, 64 KiB a frame; an unasked frame ends the connection. A read ends after 10 s of silence or when
it is slower than 64 KiB a second. At most 64 reads wait for computers at the same time.

## Findings

| # | Severity | Title | Status |
|---|----------|-------|--------|
| F1 | Low | Two members who work together can pretend to hold two copies, and then lose a file | accepted: members are invited family, and the weekly check needs the real bytes from both |
| F2 | Low | The owner of a lent computer sees when and how much of one encrypted file is read | accepted: neither name nor owner nor content is known there |
| F3 | Low | A slow computer makes its files open slowly; 64 such readers make other moved files wait | accepted: files on the main disk are not affected; the administrator sees and removes the computer |
