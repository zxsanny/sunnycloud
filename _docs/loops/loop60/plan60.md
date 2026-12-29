# Autodev Loop Plan — Loop 60

loop: 60
kind: product
confirmed: true
branch: dev
ship: false

Short loop (`worktree-isolation.md` §Short loop): one runtime version, no product code, no new task spec.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | `_docs/02_task_plans/bun-1-5/queue_item.md` |
| feature-assess | 10.5 | Feature Assessment | no | short loop |
| run-tests | 11 | Run Tests | yes | the web checks, the Word engine in its jail, audit, pinning; the Rust run in CI (no Rust test starts Bun) |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | no | no contract changes |
| security | 14 | Security Audit | yes | a runtime and three images change |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | CI builds the image with it |
| smoke | - | Smoke | yes | a Word file is edited in the locked container |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
