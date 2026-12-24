# Autodev Loop Plan — Loop 33

loop: 33
kind: product
confirmed: true
branch: loop/33-small-file-downloads
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | two ready specs |
| implement | 10 | Implement | yes | AZ-4785 (measure), then AZ-4786 (speed) |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | new scenarios of the change applier |
| update-docs | 13 | Update Docs | yes | desktop daemon module, sync_core if its contract changes |
| security | 14 | Security Audit | yes | lite (escalates to full) |
| performance | 15 | Performance Test | yes | AC-1 and AC-6 of AZ-4786, measured by hand (no suite test, owner 2026-12-02) |
| local-deploy | — | Local deploy | yes | release daemon and server |
| smoke | — | Smoke | yes | a new device downloads a real folder |
| deploy | 16 | Deploy | no | not asked for |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | no table changes |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs
| need | for | verified by | status |
|------|-----|-------------|--------|
| A machine that may take the load | measuring (AZ-4785, AC-1 and AC-6 of AZ-4786) | a throwaway GitHub-hosted runner, branch `bench/loop-33-small-files` (never merged): zxstation went down at 14:50:35 on 2026-12-23, 6 s after an earlier load test began, and rig serves the live Drive with a weak UPS | ok, nothing to ask |
| Docker | database of the server | `docker ps` on the per-user engine | ok |
