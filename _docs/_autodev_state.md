# Autodev State

## Current Step
flow: existing-code
kind: product
step: 10
name: Implement
status: in_progress
sub_step:
  phase: 11
  name: ci-parity-gate
  detail: "changes uncommitted; lint, feature legs, audit green; full suite with coverage not green yet, only time limits"
retry_count: 0
tracker: jira
loop: 53
waiting_on: a calm rig for the full test run of loop 53 (414 W at the UPS, 2026-12-28T22:30Z)
branch: dev
plan_artifact: _docs/loops/loop53/plan53.md
plan_confirmed: true
plan_step_index: 1
assess_round: 0
role: launcher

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
  - status: merged (2026-12-19T13:30Z, 66a0cf31, rebased onto dev by main)
- sunnycloud-loop-5-open-sign-up
  - path: /develop/zxsanny/sunnycloud-loop-5-open-sign-up
  - branch: loop/5-open-sign-up
  - session: uds:/run/user/1000/cc-socks/3371787.sock
  - tasks: AZ-4709 Open sign-up (3 pts)
  - status: merged (2026-12-19T13:12Z, 14ec5ce6)
- sunnycloud-loop-6-desktop-overloaded-retry-after
  - path: /develop/zxsanny/sunnycloud-loop-6-desktop-overloaded-retry-after
  - branch: loop/6-desktop-overloaded-retry-after
  - session: uds:/run/user/1000/cc-socks/3999772.sock
  - tasks: desktop-overloaded-retry-after Desktop sync waits for the server's Retry-After on a 503 overloaded (2 pts)
  - expected done: 2026-12-19T19:00Z
  - status: merged (2026-12-19, c5a41c45, merged by the worktree session at the operator's request)
- sunnycloud-loop-7-data-server-live-status
  - path: /develop/zxsanny/sunnycloud-loop-7-data-server-live-status
  - branch: loop/7-data-server-live-status
  - session: uds:/run/user/1000/cc-socks/4015517.sock
  - tasks: AZ-4554 Live data server state on the admin page over the realtime channel (5 pts)
  - expected done: 2026-12-19T21:00Z
  - status: merged (2026-12-19, 4b5c7ac6, pushed by the worktree session at the operator's request; smoke, feature-assess and security audit ran in loop 44)
- sunnycloud-loop-8-replace-published-mvp-secrets
  - path: /develop/zxsanny/sunnycloud-loop-8-replace-published-mvp-secrets
  - branch: loop/8-replace-published-mvp-secrets
  - session: uds:/run/user/1000/cc-socks/4166829.sock
  - tasks: replace-published-mvp-secrets Replace the secrets whose encrypted copies are public (3 pts)
  - expected done: 2026-12-20T18:00Z
  - status: merged (2026-12-23, b4196fc0; the full gate ran on the branch with dev 6a8266b7 in it)
- sunnycloud-loop-9-admin-folder-import
  - path: /develop/zxsanny/sunnycloud-loop-9-admin-folder-import
  - branch: loop/9-admin-folder-import
  - session: uds:/run/user/1000/cc-socks/4083122.sock
  - tasks: admin-folder-import The server owner imports a folder on the server into a person's files (3 pts)
  - expected done: 2026-12-20T00:00Z
  - status: merged (2026-12-19, 419037d9; merge gate green: 4620 tests, 8 sync-feed failures from the dev DB connection limit passed on re-run with -j 2; coverage 86.50% overall, start.rs 90.40%; the checks left over ran in loop 44)
- sunnycloud-loop-15-quota-limit-slider
  - path: /develop/zxsanny/sunnycloud-loop-15-quota-limit-slider
  - branch: loop/15-quota-limit-slider
  - tasks: quota-limit-slider The server limit on Admin, Quotas is set with a slider (2 pts)
  - expected done: 2026-12-22T12:19Z
  - status: merged (2026-12-22T11:59Z, 160a1caa)
- sunnycloud-loop-16-drive-import-stuck
  - path: /develop/zxsanny/sunnycloud-loop-16-drive-import-stuck
  - branch: loop/16-drive-import-stuck
  - session: uds:/run/user/1000/cc-socks/268362.sock
  - tasks: drive-import-stuck Google Drive import crashes on the first ordinary file (2 pts)
  - expected done: 2026-12-22T15:00Z
  - status: merged (2026-12-22T13:40Z, 34c33c01)
- sunnycloud-loop-18-drive-import-parallel
  - path: /develop/zxsanny/sunnycloud-loop-18-drive-import-parallel
  - branch: loop/18-drive-import-parallel (its loop number becomes 19)
  - session: uds:/run/user/1000/cc-socks/268362.sock
  - tasks: drive-import-parallel Google Drive import copies 4 files at once (3 pts)
  - expected done: 2026-12-22T16:00Z
  - status: merged (2026-12-22, a983aab0; 4842 tests, lint and quick gates green)
- sunnycloud-loop-23-office-editors
  - branch: loop/23-office-editors
  - tasks: AZ-4764 to AZ-4770 People edit text and code files together (29 pts)
  - status: merged (2026-12-23, 5c7b7c34; server, web and browser checks of the merge green)
- sunnycloud-loop-24-sun-beams
  - branch: loop/24-sun-beams
  - tasks: no-ticket sun beams on the logo (1 pts)
  - status: merged (2026-12-23, 16f9e162; web, desktop and mobile checks of the merge green)
- sunnycloud-loop-25-rotate-sun-beams
  - branch: loop/25-rotate-sun-beams
  - tasks: no-ticket turn the logo's sun beams (1 pts)
  - status: merged (2026-12-23, 8231dea2; web, desktop and mobile checks of the merge green)
- sunnycloud-loop-26-vault-like-folder
  - branch: loop/26-vault-like-folder
  - tasks: AZ-4761 The open vault selects and opens like a regular folder (3 pts)
  - status: merged (2026-12-23, 20fc826b; web checks and vault browser tests of the merge green)
- sunnycloud-loop-27-files-context-menu
  - branch: loop/27-files-context-menu
  - tasks: AZ-4762 Right-click menus on the Files page (5 pts)
  - status: merged (2026-12-23, 8ec80355; web checks and all browser tests of the merge green)
- excel-editor-b5025a
  - branch: loop/28-office-process, then claude/excel-editor-b5025a
  - tasks: AZ-4771 to AZ-4774 Edit Excel files together in the web app
  - status: merged (2026-12-23, df641caf with loop 29, close 5ff97ec5; server, web and browser checks of the merge green)
- word-editor-4c95f9
  - branch: claude/word-editor-4c95f9
  - tasks: AZ-4775 to AZ-4777 Edit Word files together in the web app
  - status: merged (2026-12-23, df641caf; server, web and browser checks of the merge green)
- sunnycloud-loop-31-vault-upload-progress
  - branch: loop/31-vault-upload-progress
  - tasks: AZ-4778, AZ-4779 Steady vault uploads; vault names of 256 letters (8 pts)
  - release order: the updated phone app before, or with, the web app (D73)
  - status: merged (2026-12-23, 5762079f; server, web and browser checks of the merge green)
- sunnycloud-loop-33-small-file-downloads
  - branch: loop/33-small-file-downloads
  - tasks: AZ-4785, AZ-4786 Faster small-file downloads of the desktop client (5 pts)
  - status: merged (2026-12-24, 55736de9; lint and the 783 tests of the desktop daemon and the sync libraries green)
- sunnycloud-loop-37-look-and-feel-improvements
  - branch: loop/37-look-and-feel-improvements
  - tasks: no ticket: Files toolbar icons when narrow, low folder tiles in the grid (4 pts)
  - status: merged (2026-12-24, 17c296a0, merged by the worktree session at the operator's request; types, lint, build, 1,641 web tests, 27 UI and the container browser tests of the merge green)
- sunnycloud-loop-46-zip-dragdrop-mts
  - path: /develop/zxsanny/sunnycloud/.claude/worktrees/sunnycloud-loop-46-zip-dragdrop-mts
  - branch: loop/46-zip-dragdrop-mts
  - session: uds:/run/user/1000/cc-socks/1904517.sock
  - tasks: AZ-4931 to AZ-4934 Play MTS videos, drag and drop, open and make zip files (14 pts)
  - expected done: 2026-12-28T12:00Z
  - status: merged (2026-12-27T12:17Z, 6fd24541)
- sunnycloud-loop-47-vault-word-refused
  - path: /develop/zxsanny/sunnycloud/.claude/worktrees/sunnycloud-loop-47-vault-word-refused
  - branch: loop/47-vault-word-refused
  - session: uds:/run/user/1000/cc-socks/3937303.sock
  - tasks: vault_word_with_pictures Word files with pictures open in a vault (1 pt)
  - expected done: 2026-12-28T12:00Z
  - status: merged (2026-12-27T13:47Z, 234c444e)
