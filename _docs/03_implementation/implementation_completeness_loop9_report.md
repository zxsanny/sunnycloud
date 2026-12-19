# Implementation completeness — loop 9

| Task | Spec | Status | Batch | Notes |
|------|------|--------|-------|-------|
| AZ-4718 admin folder import | `_docs/02_tasks/done/AZ-4718_admin_folder_import.md` | Done (In Testing) | 275 | All 8 review findings fixed; IMP-1..IMP-8 implemented |

Acceptance (IMP-1..IMP-8): the planner rules (IMP-1..IMP-6 decisions) are covered by 8 unit tests in
`src/components/03_transfer/src/import/plan_tests.rs`. The database and filesystem paths (folder creation, upload,
commit, mtime kept, progress lines) are not yet checked end to end: the real import on the local stack was not run
before the operator asked to merge (leftover `_docs/_process_leftovers/2026-12-19_folder-import-not-run-checks.md`).

Not run in this loop at the operator's request (push and merge first): feature-assess, the full security review, local
deploy and smoke. CI-parity: partial (coverage still running at hand-off; the merge gate runs it).
