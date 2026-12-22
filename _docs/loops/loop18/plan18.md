# Autodev Loop Plan — Loop 18

loop: 18
kind: product
confirmed: true
branch: dev
ship: false
origin: operator

Work: AZ-4746 to AZ-4752, files leave a full main disk and the shared space grows (31 points).

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | done at intake |
| implement | 10 | Implement | yes | AZ-4746 to AZ-4752 |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | AC-2, AC-39, AC-43, AC-73, AC-74 change |
| update-docs | 13 | Update Docs | yes | contracts, component 21, data model, ADR |
| security | 14 | Security Audit | yes | `full`: new long-lived connection, files that exist only on other computers |
| performance | 15 | Performance Test | no | no new number; opening time is measured in the smoke run |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | two containers of two people join as lending computers |
| deploy | 16 | Deploy | no | not a ship loop |
| release | 16.5 | Release | no | |
| migration | 16.7 | Cutover | no | additive tables only |
| retrospective | 17 | Retrospective | no | routine |

## Needs
| need | for | verified by | status |
|------|-----|-------------|--------|
| Linux host with Docker for two lending computers | smoke | this machine | ok |
| Two real computers of two people | the first real move, after a release | connected computers on the admin page | later |

## Implementation
Built in one batch (293), since each part is only useful with the one before it: AZ-4746 to AZ-4752, all done.
Gates: 4839 server tests, 2 failures repeated green (a rare leftover file, fixed; a time limit under load), 1305 tests again after
the last change; coverage 85.26 %; 1393 web tests; lint and quick gates green; smoke 12/12.
