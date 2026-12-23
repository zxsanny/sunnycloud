# Autodev loop record — loop 10

loop: 10
branch: dev
plan_artifact: _docs/loops/loop10/plan10.md
tasks_shipped: [AZ-4722_google_drive_connection, AZ-4723_google_drive_import_job, AZ-4724_google_drive_keep_in_sync, AZ-4725_google_drive_progress_frames, AZ-4726_google_drive_web_page, AZ-4731_google_drive_folder_picker, AZ-4732_google_drive_revoke_at_erase_and_audit]
origin: operator
leftovers: [_docs/02_tasks/backlog/google-drive-listing-ceiling.md]
smoke: PASS
smoke_artifact: _docs/loops/loop10/smoke10.md
assessment_artifact: _docs/loops/loop10/assessment10.md
decisions_artifact: _docs/02_task_plans/google-drive-import/decisions.md
loop_end_merge: stage+main   # not run: origin has no stage or main branch and no workflow uses them (checked 2026-12-21)

Epic AZ-4721: a person connects Google Drive (`drive.readonly`), copies the whole Drive or chosen folders into
"Google Drive" in their files, keeps it in sync, and sees live progress. Started on a Mac clone; finished on
zxstation. Assessment round 1 CLARIFY (D17, D19, D20, owner chose A for all on 2026-12-20) added AZ-4731 (folder
picker) and AZ-4732 (revoke the Google grant at erase, audit connect and disconnect); round 2 COMPLETE.
Tests: 4731 Rust (1 timing failure under load, passed 8/8 alone), coverage 87.83% overall and every critical path
at or above 90%; web CI green; black-box core 130 passed, perf tier waived. Also fixed on `dev`: the tree tests'
transfer config missed five Drive fields (red CI on `dev` since the Drive work), and the stack self-test still
counted 28 e2e-ctl actions after AZ-4027 added `vault-swap`. Security: PASS_WITH_WARNINGS
(`_docs/05_security/security_report_loop10_google_drive_import.md`); the Medium (unbounded Drive listing) is the
queue item above. Smoke: 7/7 local checks by the agent; deployed to rig 2026-12-21 (`4b99b52f`, import on per `sunnycloud doctor`); the real-Google walk is the operator's.
