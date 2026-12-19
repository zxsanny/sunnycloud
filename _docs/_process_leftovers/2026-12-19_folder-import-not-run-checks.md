---
kind: process
timestamp: 2026-12-19T17:12Z
blocked_action: loop 9 (AZ-4718 admin folder import) plan steps feature-assess, security (full), local-deploy, smoke
reason: the operator asked to push and merge before these steps ran ("push now with merge")
---

# Folder import: checks not run before the merge

Replay payload (run on `dev` after the merge of `loop/9-admin-folder-import`):

1. Coverage: `scripts/ci/check-coverage.sh` (75 % / 90 %) — was still running at hand-off; the merge gate runs it.
2. Feature-assess of AZ-4718 against `_docs/03_implementation/batch_275_loop9_report.md` § Discovered.
3. Security review of the import (source folder read as the api user, links never followed, vault refused, quota).
4. Smoke on the local stack: create a test account, make a folder with nested files, a link, a refused name, an empty
   file and a >2 MiB file; run `sunnycloud admin import <folder> --account <id> --into Imported` (a one-off api
   container with the folder mounted read-only, as in `rig_runbook.md` § Import a folder). Check IMP-1 (totals add up),
   IMP-2 (re-run: 0 bytes read, all already there), IMP-3 (touch one file: one new revision), IMP-4 (quota below the
   size: refusal names needed and free), IMP-5 (skips listed), IMP-6 (`--into` a vault folder: exit 3), IMP-7 (a line
   every 2 s), IMP-8 (`client_mtime` equals the source mtime to the second), and that a device sees the files.
