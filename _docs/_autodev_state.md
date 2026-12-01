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
  detail: "batch 155 (AZ-4427 decoder restart policy + AZ-4430 deploy lint, AZ-4428 dead decoder keys, AZ-4429 server test public url) in progress, 3 workers, targets src/target/w155-*. Never bun run build in the checkout. Free disk: delete src/target/w* before checks."
retry_count: 0
tracker: jira
loop: 1
waiting_on: needs N4 (kvm group), N5 (Windows host), N2; decision D17; owner questions in the batch 150/151 reports, OPERATOR_TODO, 2026-12-01T10:30Z
branch:
plan_artifact:
plan_confirmed: false
plan_step_index: 0
assess_round: 0
