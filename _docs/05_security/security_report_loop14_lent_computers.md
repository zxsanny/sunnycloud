# Security Audit Report — Computers of members that keep encrypted copies (loop 14)

**Date**: 2026-12-22
**Scope**: the diff of AZ-4739 to AZ-4745: the join code and the computer's token, 15 paths under `/api/v1/storage-machine*` and
`/api/v1/admin/storage-*`, the hand-out, proof, erase and repair rules (21), the staged answers (04), the live frames (11), the
program and setup package that run on a member's computer, the pages. Planned as `full`: a new credential, a new public route and
other people's files. The repository-wide audit of 2026-11-30 stays as it is in the other files of this folder.
**Verdict**: PASS_WITH_WARNINGS

## Summary

| Severity | Count |
|----------|-------|
| Critical | 0 |
| High     | 0 |
| Medium   | 0 |
| Low      | 3 (accepted) |

## Dependencies

`cargo deny check advisories`: ok. `bun audit`: no vulnerabilities (302 packages). No new third-party version: the lockfile gains
only edges between crates already there.

## Who is trusted with what

The owner of a lent computer is not trusted. That person can read, change, withhold or delete everything on it and can run any
program with its token. What they get is ciphertext with random ids; no key, file name, owner or database row is sent
(real run: no readable text and no name on the lent disk, `_docs/loops/loop14/smoke14.md`).

## OWASP Top 10 Assessment

| Category | Status | Evidence |
|----------|--------|----------|
| Broken Access Control | PASS | the computer's id comes from its token only and is bound in every statement (`21/src/lent/repo.rs`); another member's computer is 404; the administrator routes and the live list of all computers apply the administrator rule in 21; a removed computer is refused at its next call |
| Cryptographic Failures | PASS | https only, http for loopback only, no redirect and no proxy (`21/src/https.rs`); files leave as stored, encrypted; a proof is keyed with fresh random bytes and compared in constant time |
| Injection | PASS | constant SQL with bound arrays; on the lent disk every path is built from a parsed uuid (`lender/store.rs`); the setup script passes the code through stdin, not a command line |
| Insecure Design | F1, F2, F3 Low | below; a proof cannot be borrowed from the server (nothing is handed out while a question is open); nothing counts as a copy before it is proven; a mass deletion waits for an administrator |
| Security Misconfiguration | PASS | the container runs as the folder's owner, read-only, without capabilities, with one writable folder that must exist (`deploy/storage-machine/compose.yml`); it opens no port |
| Vulnerable Components | PASS | above |
| Identification and Authentication Failures | PASS | join code and token are 256 random bits, stored as SHA-256, each with a prefix of its own; the code works once and expires; every refusal of a join is alike; the token file is mode 0600 |
| Software and Data Integrity Failures | PASS | a repair from a lent computer is installed only after the main server decrypted and checked it against its own record; a rejected copy loses its proof |
| Security Logging and Monitoring Failures | PASS | join, removal, permission, release of a stopped erase and every repair are audited, ids only |
| SSRF | PASS | the server calls no lent computer; the computer calls the server |

## Findings

| # | Severity | Category | Location | Title | Status |
|---|----------|----------|----------|-------|--------|
| F1 | Low | Insecure Design (DoS) | `21/src/lent/repo.rs` `ADOPT` | A hostile computer can report files it never had and so add rows | accepted: only a person who may lend can do it, each request body is limited, the administrator sees and removes the computer |
| F2 | Low | Insecure Design | `21/src/copy/intake.rs` | A repair that stops half way leaves its staged part on the server | accepted: at most the length of that one damaged file per computer, encrypted, used again when the offer goes on |
| F3 | Low | Privacy | D68, ADR-023 | A computer that never comes back keeps its encrypted copies | accepted by the owner (2026-12-22, "erase when it reconnects"); AC-27 and the privacy page say so; without the server's keys the copies cannot be read |

F1, remediation if it is ever abused: refuse unknown files above a count per computer.

## Open `revisit-security` rows

The four decisions of this loop (`_docs/02_task_plans/storage-machines-of-members/decisions.md`) were flagged; each was checked:

| Decision | Result |
|---|---|
| D1, a separate kind (D67) | sound: own table, token prefix and routes; no statement of a data server reads a lent computer or the other way round; only assigned files are handed out, ranges are required and at most 64 MiB; a disabled or deleted owner's computer is refused |
| D2, random questions (D68) | sound: a fresh random key per question, keyed hash over the whole stored file, compared in constant time; an unanswered question ends the proof; nothing is dropped from the main server in this loop |
| D3, erase at reconnect (D69) | sound as accepted, F3; nothing is erased because of a refusal, an error or a missing row |
| D4, each registered person (D70) | sound: people who signed up by themselves are refused until an administrator allows it |

AZ-4746 (files leave the main server) must look at D2 again: there a false proof would lose a file.
