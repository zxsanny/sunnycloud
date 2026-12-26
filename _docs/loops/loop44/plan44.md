# Autodev Loop Plan — Loop 44

loop: 44
kind: product
confirmed: true
branch: dev
ship: false
origin: agent (the queue has no ready item; this runs the checks that loops 7 and 9 skipped before their merge)

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| implement | 10 | Implement | yes | AZ-4718: what the review finds |
| feature-assess | 10.5 | Feature Assessment | yes | AZ-4554 (loop 7) and AZ-4718 (loop 9) |
| run-tests | 11 | Run Tests | yes | lint, the server package on rig; the full suite in CI after the push |
| update-docs | 13 | Update Docs | yes | contract `folder_import.md` |
| security | 14 | Security Audit | yes | `full` in the plans of loops 7 and 9, not run then |
| smoke | - | Smoke | yes | a real import with the real program and database |
| deploy | 16 | Deploy | no | no ship intent; the editors' release is on hold (owner, 2026-12-26) |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation

| batch | tasks | status |
|-------|-------|--------|
| 1 | AZ-4718 follow-up: no link followed after the walk; names shown without control characters | done |

## Needs

none
