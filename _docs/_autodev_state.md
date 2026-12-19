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
  detail: "Deployed a9c3da1c to drive.zxsanny.com with the vault on (2026-12-19); next: team spaces AZ-4474..4500, then the iOS vault"
retry_count: 0
tracker: jira
loop: 1
waiting_on: needs N6, N7, N9, N13, N19, N20
branch:
plan_artifact:
plan_confirmed: false
plan_step_index: 0
assess_round: 0

## Worktrees

- strange-margulis-4de3d1
  - branch: claude/strange-margulis-4de3d1 (deleted)
  - tasks: AZ-3906, AZ-3904, AZ-3917, AZ-3668 to AZ-3670, AZ-3895 to AZ-3900
  - status: merged (2026-12-11T20:25Z, b7900f2)
- sunnycloud-loop-1-text-editor
  - branch: loop/1-text-editor
  - tasks: AZ-4635 The web app edits text files (3 pts)
  - status: merged (2026-12-15, 331073b)
- sunnycloud-loop-2-vault
  - branch: loop/2-vault
  - tasks: AZ-4659, AZ-4662, AZ-4013 to AZ-4018, AZ-3954, AZ-4025 to AZ-4027, AZ-3928, AZ-3675
  - status: merged (2026-12-17T13:32Z, e6c8cf89)
- sunnycloud-loop-3-drive-like-files
  - path: /develop/zxsanny/sunnycloud-loop-3-drive-like-files
  - branch: loop/3-drive-like-files
  - session: uds:/run/user/1000/cc-socks/2724563.sock
  - tasks: drive-like-files The Files page works like Google Drive: click selection, keyboard, viewer arrows (5 pts)
  - expected done: 2026-12-19T12:00Z
  - status: merged (2026-12-18T15:55Z, 4a3ccc66)
- sunnycloud-loop-4-waiting-requests-per-person
  - path: /develop/zxsanny/sunnycloud-loop-4-waiting-requests-per-person
  - branch: loop/4-waiting-requests-per-person
  - session: uds:/run/user/1000/cc-socks/3190187.sock
  - tasks: AZ-4704 Per-person cap on writes under way
  - status: merge conflict: scripts/dev/acceptance-lib.sh, src/web/openapi/openapi.json, 3 _docs tables (2026-12-19T12:45Z); MERGE-FAILED sent, needs a rebase onto dev
- sunnycloud-loop-5-open-sign-up
  - path: /develop/zxsanny/sunnycloud-loop-5-open-sign-up
  - branch: loop/5-open-sign-up
  - session: uds:/run/user/1000/cc-socks/3371787.sock
  - tasks: AZ-4709 Open sign-up (3 pts)
  - status: merged (2026-12-19T13:12Z, 14ec5ce6)
