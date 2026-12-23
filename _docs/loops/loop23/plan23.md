# Autodev Loop Plan — Loop 23

loop: 23
kind: product
confirmed: true
branch: loop/23-office-editors
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| new-task | 9 | New Task | yes | research, decisions, epic AZ-4763 with AZ-4764 to AZ-4777 |
| implement | 10 | Implement | yes | AZ-4764 to AZ-4770: the engine proof, and live editing of text and code |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | server and web |
| test-spec-sync | 12 | Test-Spec Sync | yes | AC-95 to AC-97 |
| update-docs | 13 | Update Docs | yes | component 22, contract `live_edit.md`, ADR-025 |
| security | 14 | Security Audit | yes | `lite`, inside the independent review: a new socket that takes binary edits |
| performance | 15 | Performance Test | no | no latency or load criterion |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | always |
| deploy | 16 | Deploy | no | not asked |
| release | 16.5 | Release | no | not asked |
| retrospective | 17 | Retrospective | no | routine loop |

Excel (AZ-4771 to AZ-4774) and Word (AZ-4775 to AZ-4777) are later loops on the same rooms.

## Needs
None for this loop. AZ-4775 (Word) needs the owner's decision: a JavaScript runtime on the server, or our own additions to
the Rust writer.
