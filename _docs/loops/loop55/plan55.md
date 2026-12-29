# Autodev Loop Plan — Loop 55

loop: 55
kind: product
confirmed: true
branch: dev
ship: false

Short loop (`worktree-isolation.md` §Short loop): one library version, no product code, no new task spec.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | `_docs/02_task_plans/rusqlite-0-43/queue_item.md` |
| feature-assess | 10.5 | Feature Assessment | no | short loop |
| run-tests | 11 | Run Tests | yes | an index file of the old version opened by the new one; lint, the full Rust run, the feature legs, audit, pinning |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | yes | the lowest Rust version in `architecture.md` |
| security | 14 | Security Audit | yes | a dependency changes |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | the desktop daemon and the phone library are built from the new lock file |
| smoke | - | Smoke | yes | an existing index keeps its content |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
