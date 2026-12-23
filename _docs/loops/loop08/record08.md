# Autodev loop record — loop 8

loop: 8
branch: loop/8-replace-published-mvp-secrets
plan_artifact: _docs/loops/loop08/plan08.md
tasks_shipped: [AZ-4760_replace_published_secrets]
origin: operator
leftovers: []
smoke: PASS (agent-verified)
smoke_artifact: _docs/loops/loop08/smoke08.md
assessment_artifact: _docs/loops/loop08/assessment08.md
decisions_artifact: _docs/02_task_plans/replace-published-mvp-secrets/decisions.md
loop_end_merge: not run here (worktree; the main session merges)

CI-parity on the merge with dev `6a8266b7`: PASS. `rust-lint.sh` steps 1 to 7, then 8 and 9 in a second run (the first
stopped at step 8: the `psql` wrapper could not see the repository); `check-coverage.sh` (4857 tests, gate OK); the vault,
test-clock and test_hold legs (604 tests); `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`,
`check-audit-sql`, `secrets-check`; shellcheck.

Goes live with the next release: the name "Google". The secrets are live already.
