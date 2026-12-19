# Autodev loop record — loop 5

loop: 5
branch: loop/5-open-sign-up
plan_artifact: _docs/02_tasks/done/AZ-4709_open_sign_up.md   # one task from the operator, no separate plan file
tasks_shipped: [AZ-4709_open_sign_up]
origin: operator
leftovers: [_docs/_process_leftovers/2026-12-19_blobstore-retention-default-test.md]   # older than this loop, found by the full suite
smoke: PASS (agent-verified)
smoke_artifact: _docs/loops/loop05/smoke05.md
decisions: owner chose "anyone, with a small quota" (2026-12-19, after a second opinion that recommended allowlisted emails only); defaults sign_up_quota 5GiB and sign_up_account_limit 50 picked by the agent, both config keys
not_run: sunnycloud-server pipeline_db_restore (5 tests, need pg_dump 18 on the host; CI runs them)
loop_end_merge: stage+main   # not run here: a worktree close pushes its branch only
