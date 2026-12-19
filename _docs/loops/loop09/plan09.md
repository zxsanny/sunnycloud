# Autodev Loop Plan — Loop 9

loop: 9
kind: product
confirmed: true
branch: loop/9-admin-folder-import
ship: false
origin: operator

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 5 points, one task (AZ-4718) |
| implement | 10 | Implement | yes | AZ-4718 |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | new ACs IMP-1..8 |
| update-docs | 13 | Update Docs | yes | new port `FolderImport`, new CLI command, module layout |
| security | 14 | Security Audit | yes | `full` pre-selected: complexity 5, untrusted input (file names and paths from the source folder) |
| performance | 15 | Performance Test | no | no latency or throughput AC (400 GB run is accepted-risk) |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | a real import on the local stack (AC-7, AC-8) |
| deploy | 16 | Deploy | no | not a ship loop |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | no schema change |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none

Questions ahead: not scanned in this worktree session; left to the main session's next P1.
