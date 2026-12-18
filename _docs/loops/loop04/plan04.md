# Autodev Loop Plan — Loop 4

loop: 4
kind: product
confirmed: true
branch: loop/4-waiting-requests-per-person
ship: false

Task: AZ-4704 One person cannot use up all database connections (3 pts), worktree session beside the main session's
Trash loop (operator pick 2026-12-18).

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 3 points |
| implement | 10 | Implement | yes | AZ-4704 |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | no | new behaviour is task-level, covered by the task's unit and router tests; no project AC changed |
| update-docs | 13 | Update Docs | yes | API surface, client protocol and config contracts change |
| security | 14 | Security Audit | yes | `lite`: an abuse limit on authenticated routes |
| performance | 15 | Performance Test | no | no latency or throughput AC; the check is in-memory |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | always |
| deploy | 16 | Deploy | no | not a ship loop; the main session decides the production deploy |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | no data store change |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

| need | for | verified by | status |
|------|-----|-------------|--------|
| dev database on 127.0.0.1:57432 | run-tests (DB-backed suites) | `pg_isready` | checked at run-tests |
| none from the operator | — | — | ok |
