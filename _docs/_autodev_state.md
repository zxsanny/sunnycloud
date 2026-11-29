# Autodev State

## Current Step
flow: greenfield
kind: setup
step: 7
name: Implement
status: in_progress
sub_step:
  phase: 2
  name: batch-loop
  detail: "batch 147 committed 19327e3 (AZ-3935: the API serves the web bundle; batches 146-147: ca09d30, 19327e3). Next: batch 148 AZ-3950 Playwright web harness (carries AZ-3935 browser legs) and AZ-3956 design tokens; then cumulative review 146-148. AZ-4403 waits for D15. Never bun run build in the checkout: src/web/dist is the live MVP site. Dev DB sunnycloud-pg18 127.0.0.1:57432; PG18 client wrappers needed; cargo targets under src/target/; bun in /home/zxsanny/.bun/bin."
retry_count: 0
tracker: jira
loop: 1
waiting_on: owner decision D15 and need N2 (OPERATOR_TODO), 2026-11-29T09:30Z; N1 postponed by the operator
branch:
plan_artifact:
plan_confirmed: false
plan_step_index: 0
assess_round: 0
