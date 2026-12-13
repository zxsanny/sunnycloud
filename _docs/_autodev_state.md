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
  detail: "todo tasks wait on the owner (N1, N8, N13, N16); AZ-4617 spike done (D37 B: full ffmpeg); AZ-4619 to AZ-4622 in testing; AZ-4005 iPhone leg waits for N16; AZ-3975, AZ-3977, AZ-3976 (PhotoKit code not run on a device) done on zxmac; AZ-3978, AZ-3979, AZ-3982, AZ-4628 (iOS app, launches in the simulator) done; nothing iOS has run on a device; AZ-3980, AZ-3981 done too; AZ-3921 macOS spike done, AZ-3919 done (real-bundle checks in AZ-3920), AZ-3920 done (notarising needs N19), AZ-3912 next"
retry_count: 0
tracker: jira
loop: 1
waiting_on: needs N12 (reference machines), N6 (backup destination), N7 (zxstation disk), N8 (zxstation isolation, before AZ-4517), N9 (check-in service, for AZ-4520), N19 (macOS Developer ID, version 1.1), N13 to N17 (phones, Mac, iPhone, NVDA)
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
