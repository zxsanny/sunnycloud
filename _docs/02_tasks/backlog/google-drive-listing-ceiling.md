---
kind: queue-item
order: 557
source: security audit loop 10 (`_docs/05_security/security_report_loop10_google_drive_import.md`, F1 Medium, F2 Low), 2026-12-20
origin: agent
severity: medium
depends_on: [AZ-4723, AZ-4724]
status: blocked
blocked_on: D65 (2026-12-21: the ceiling value, `_docs/OPERATOR_TODO.md`)
created: 2026-12-20
---
# Google Drive import: a ceiling on a listing, and no file names in error logs

## Problem
The Drive import's planning reads every page of the person's Drive listing into memory before it plans
(`03_transfer/src/import/drive/planning.rs:57-79`), and Keep in sync reads the change list the same way
(`syncing.rs:155-181`). Only one page is capped (8 MiB). A Drive with millions of items, or "include shared" over
large shared folders, makes one job cycle hold gigabytes and can stop the server for everyone; a page token Google
repeats would loop forever. Separately, fault texts carry the person's Drive paths (`planning.rs:131-136`,
`import/write.rs`) or a serde message quoting Google's answer (`google.rs:429`), and `job.rs:215` logs them at ERROR.

## Outcome
1. A listing (and one change read) stops past a ceiling of items or pages, and on a page token Google repeats; the run
   ends with a failure the page explains ("Your Google Drive is larger than this server imports at once").
2. Fault texts name the Drive id or the plan's ordinal, never a path or a file name; serde messages keep only line and
   column.

## Open question for the owner
The ceiling: the epic's example is 60,950 files; a value such as 500,000 items keeps memory near 150-200 MB. Decide at
intake: `_docs/OPERATOR_TODO.md` D65.

## Also check (not verified by the audit)
- A move by Keep in sync (`syncing.rs:217`, `TreeService::update_node`) cannot put a file into a vault.
- A target folder moved into a vault after planning refuses the next copy.

## Acceptance checks
Unit tests of core logic only (owner, 2026-12-02): a listing past the ceiling ends the run with the new failure and
holds no more than the ceiling; a repeated page token ends it; a planning fault's text holds no path.
