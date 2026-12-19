# Autodev loop record — loop 4

loop: 4
branch: loop/4-waiting-requests-per-person
plan_artifact: _docs/loops/loop04/plan04.md
tasks_shipped: [AZ-4704_writes_per_person]
origin: agent
leftovers: [_docs/02_tasks/backlog/desktop-overloaded-retry-after.md]
smoke: PASS
smoke_artifact: _docs/loops/loop04/smoke04.md
assessment_artifact: _docs/loops/loop04/assessment04.md
decisions_artifact: _docs/02_task_plans/waiting-requests-per-person/decisions.md
loop_end_merge: stage+main

Worktree loop beside the main session. One person may have 16 writes under way; the 17th is answered 503 `overloaded`
with `Retry-After: 1` before its body is read (WR-1, operator 2026-12-18: 16). Security: lite escalated on size,
scoped audit PASS (`_docs/05_security/security_report_loop4_writes_per_person.md`). Also fixed on this branch:
`scripts/dev/acceptance-lib.sh` stopped `acceptance-up.sh` silently when the data folder did not exist yet.

Run tests: workspace unit and integration (CI-parity, batch report): passed apart from 5 restore tests that need
`pg_dump` (no PostgreSQL client on this host); coverage 89.09%, critical paths at or above 90%. Black-box `core`
(`tests/run.sh --profile core`, perf cases `test_pt_*` left out: perf tier waived 2026-12-02, and PT-12-1's
100,000-file seeding ran past 20 minutes): 130 passed, 1 failed, 68 skipped (4 NOT-RUN NO-SERVICE). The failure is
already on `dev`: `selftests/stack/test_ctl_stub.py` counts 28 e2e-ctl actions, `tests/tools/e2e-ctl/actions.json` has
29 since 46d2fc60 (AZ-4027); not touched here. The perf seeding sends 16 folder creates at once per person, at the cap
and never over it. Host fix for the stack runs: gotcha `worktree-files-are-unreadable-to-containers.md`.
