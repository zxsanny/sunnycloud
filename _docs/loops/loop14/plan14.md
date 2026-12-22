# Autodev Loop Plan — Loop 14

loop: 14
kind: product
confirmed: true
branch: dev
ship: false
origin: operator

Work: AZ-4739 to AZ-4745, computers of family members keep encrypted second copies (31 points; the owner saw 33 on 2026-12-22 and
said "implement it"). The shared space over all disks (AZ-4746) is the loop after this one.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | done at intake |
| implement | 10 | Implement | yes | AZ-4739 to AZ-4745 |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | AC-27 changes, new criteria |
| update-docs | 13 | Update Docs | yes | contracts, component 21, data model, ADR |
| security | 14 | Security Audit | yes | `full`: new credential, public route, other people's files |
| performance | 15 | Performance Test | no | no AC with a number; copying is paced |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | a second container on this machine joins as a lending computer |
| deploy | 16 | Deploy | no | not a ship loop |
| release | 16.5 | Release | no | |
| migration | 16.7 | Cutover | no | additive tables only |
| retrospective | 17 | Retrospective | no | routine |

## Needs
| need | for | verified by | status |
|------|-----|-------------|--------|
| Linux host with Docker for a lending computer | smoke | this machine | ok |
| Two computers of different members | AZ-4746 on real machines, not this loop | connected machines on the admin page | later |

## Implementation
Batches: 1 AZ-4739; 2 AZ-4740 and AZ-4741; 3 AZ-4742; 4 AZ-4743 and AZ-4745 (disjoint files); 5 AZ-4744.
[AZ-4739] A person can get a one-time code for a computer that lends disk space and exchange it for that computer's own token; the owner or an administrator removes it. Invited people may lend, others after an administrator allows it. Nothing uses it yet: the routes, the program and the pages follow.
[AZ-4740] The server gives every file an encrypted copy on two people's computers, keeps the list of who holds what, and orders copies erased 30 days after a file is deleted, at once for a deleted account. A mass deletion waits for an administrator.
[AZ-4741] A copy counts only after the computer answers a random question about the whole file; it is asked again every 30 days, and one that stops answering stops counting.
[AZ-4742] The web addresses for all of this: joining, the computer's own calls, a person's computers, the administrator's list and permission.
[AZ-4743] The program for a member's computer: one file to unpack, one command with a folder and a size, and it runs by itself. It asks the server what to keep, proves it, erases only when told to, and never uses more than the size given.
[AZ-4745] A person adds, follows and removes their computers on the Account page; the administrator sees all of them, says who may lend and releases a stopped mass erasing. The rows change by themselves. The data servers tab now does so too; before, it changed only on a reload.
[AZ-4744] A file the server lost or finds damaged comes back from a member's computer, and is taken only after the server's own check.
