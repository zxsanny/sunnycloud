# Autodev Loop Plan — Loop 40

loop: 40
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 3 points |
| implement | 10 | Implement | yes | grid-folders-first-across-pages |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the full suite on rig, 24 threads |
| test-spec-sync | 12 | Test-Spec Sync | no | no project AC changed |
| update-docs | 13 | Update Docs | yes | contracts of 02, 06 and 11 |
| security | 14 | Security Audit | yes | `lite`: a query parameter from outside |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | done, without the sandbox (N29) |
| smoke | - | Smoke | yes | PASS, agent-verified |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

| need | for | verified by | status |
|------|-----|-------------|--------|
| The owner's word on where the full suite and the local stack run (rig's UPS, N28) | run-tests, local-deploy, smoke | `upsc eaton ups.status` | done 2026-12-25: rig, at most 24 threads |
| How the acceptance stack runs on rig (N29) | local-deploy, smoke | the walk of `smoke40.md` has run | done 2026-12-25: without the sandbox, on 127.0.0.1 |
