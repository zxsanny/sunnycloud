# Autodev Loop Plan — Loop 53

loop: 53
kind: product
confirmed: true
branch: dev
ship: false

Short loop (`worktree-isolation.md` §Short loop): four version pins, no product code, no new task spec.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | `_docs/02_task_plans/hygiene-53/queue_item.md` |
| feature-assess | 10.5 | Feature Assessment | no | short loop |
| run-tests | 11 | Run Tests | yes | lint, the full Rust run with coverage, the feature legs, audit, pinning |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | no | no contract changes |
| security | 14 | Security Audit | yes | a dependency and image change is sensitive |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | the server program built from the new lock file is started once |
| smoke | - | Smoke | yes | the programs start; CI builds the images |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
