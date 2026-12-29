# Autodev Loop Plan — Loop 61

loop: 61
kind: product
confirmed: true
branch: dev
ship: false

Short loop (`worktree-isolation.md` §Short loop): two library versions and a test limit, no product code, no new task spec.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | `_docs/02_task_plans/hygiene-61/queue_item.md` |
| feature-assess | 10.5 | Feature Assessment | no | short loop |
| run-tests | 11 | Run Tests | yes | lint, the full Rust run with coverage, the feature legs, the vault core's checks, audit, pinning |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | no | no contract changes |
| security | 14 | Security Audit | yes | a dependency change is sensitive, and one of them hashes the vault's data |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | the server program built from the new lock file is started once |
| smoke | - | Smoke | yes | hashes and the place of an address are the same as before; CI builds the images |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
