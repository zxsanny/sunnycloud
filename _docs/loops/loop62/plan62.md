# Autodev Loop Plan — Loop 62

loop: 62
kind: product
confirmed: true
branch: dev
ship: false

Short loop (`worktree-isolation.md` §Short loop): a setting in three developer scripts, no product code, no new task spec.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | `_docs/02_task_plans/hygiene-62/queue_item.md` |
| feature-assess | 10.5 | Feature Assessment | no | short loop |
| run-tests | 11 | Run Tests | yes | shellcheck and real starts on rig; no Rust or web code changes, and the owner wants no tests of developer scripts |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | yes | the runbook and the gotcha about rig |
| security | 14 | Security Audit | yes | it loosens an isolation |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | the stack itself |
| smoke | - | Smoke | yes | the acceptance checks |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
