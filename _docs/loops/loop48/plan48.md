# Autodev Loop Plan — Loop 48

loop: 48
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one task |
| implement | 10 | Implement | yes | rust-full-test-run-time: measure, fix the causes, list the long tests |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | two full runs are the task itself; lint and coverage before the push |
| test-spec-sync | 12 | Test-Spec Sync | no | no test changes its size before the owner decides (D89) |
| update-docs | 13 | Update Docs | yes | `test_time_analysis.md`, the rig gotcha |
| security | 14 | Security Audit | no | only test support, test settings and the unoptimised build profile change; the release build does not |
| performance | 15 | Performance Test | no | no product code changes |
| local-deploy | - | Local deploy | yes | the test database and the test programs built from this commit; nothing the server runs changes |
| smoke | - | Smoke | yes | the full test run |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |
