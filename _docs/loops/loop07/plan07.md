# Autodev Loop Plan — Loop 7

loop: 7
kind: product
confirmed: true
branch: loop/7-data-server-live-status
ship: false
origin: agent (queue item, operator picked it for this worktree 2026-12-19)

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| new-task | 9 | New Task | not_in_plan | spec written at intake: `_docs/02_tasks/in_progress/AZ-4554_data_server_live_status.md` |
| decompose-feature | 9.5 | Decompose | no | 5 points, one task |
| implement | 10 | Implement | yes | AZ-4554 |
| feature-assess | 10.5 | Feature Assess | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test Spec Sync | yes | new realtime scenarios (rows, admin only, demote 4401) and an identity rule |
| update-docs | 13 | Update Docs | yes | contracts `realtime.md` and `account_admin_and_guard.md` change |
| security | 14 | Security Audit | yes | `full`: authorisation (DS-1, revisit-security), complexity 5 |
| performance | 15 | Performance | no | no latency or load NFR beyond the 6 s push bound, covered by tests |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | always |
| deploy | 16 | Deploy | no | worktree loop; the main session merges |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Migration | no | no data change |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

| need | for | verified by | status |
|------|-----|-------------|--------|
| none beyond the local stack and PostgreSQL the tests already use | run-tests, smoke | — | ok |

Questions ahead: not scanned from this worktree; the main session's own P1 scans the queue and owns `_docs/OPERATOR_TODO.md`.

## Implementation

| batch | tasks | files | review | commit |
|-------|-------|-------|--------|--------|
| AZ-4554 | AZ-4554 | 11 `realtime/{admin_frames,data_servers}.rs` (new), `frames.rs`, `session.rs`, `mod.rs`; 01 `account_repo.rs`, `accounts.rs`; server `identity_commands.rs`; web `lib/realtime/*`, `pages/admin/{DataServersTab,DataServerGate}.svelte`, `dataServers.ts`; tests in 01, 07, 11, server, web; contracts `realtime.md` 0.5.0, `account_admin_and_guard.md` 1.5.0 | PASS_WITH_WARNINGS (2 Low) | batch commit |
