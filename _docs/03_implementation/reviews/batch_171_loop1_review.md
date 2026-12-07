# Review, batch 171, loop 1: AZ-4564 stale staged blob files, AZ-4565 decoder config hygiene

**Batch**: AZ-4564, AZ-4565 | **Date**: 2026-12-07 | **Verdict**: PASS_WITH_WARNINGS

## Findings

| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| F1 | Low | Bug | `src/components/04_blobstore/src/orphan_sweeper/mod.rs` (`delete_stages`) | With the smallest allowed `orphan_sweep_age` (1 m, test configs) a staged file that is being verified, not written, for over a minute could be removed |
| F2 | Low | Spec-Gap | `src/decoder/src/exec.rs` (`child_limits`) | AZ-4565 AC-3's log line has no automated check |

### Finding Details

**F1: a long verification under a 1-minute sweep age** (Low / Bug)
- Location: `delete_stages`, re-check by modification time.
- Description: an offer writes to its staging file at least every MiB, then syncs it, checks its chunks and renames it.
  The check reads but does not write, so a staged file of many GiB under verification keeps its last write time for
  the length of that read. The production default age is 48 h and the floor is 1 m. Below the time a verification
  takes, a removal makes the offer's rename fail (`NotFound`): the offer answers an I/O error and is retried; no blob
  file is touched and nothing is lost.
- Suggestion: none now; recorded. If a short age is ever used in production, touch the staged file before the check.
- Task: AZ-4564.

**F2: AC-3 log line verified by reading only** (Low / Spec-Gap)
- Description: the early wall refusal happens only when one child ends exactly as the job's wall runs out, a race no
  black-box test can force, and the decoder crate has no log capture seam. Adding one would be test infrastructure
  (owner, 2026-12-02: no infra tests). The refusal kind itself stays covered (`exec.rs` unit tests of `remaining`,
  `image_hostile.rs` three-children case).
- Suggestion: accept; skipped-with-reason in the batch report.
- Task: AZ-4565.

## Checked and found sound

- Staging names are parsed (blob id in its own prefix folder, exactly 16 lowercase hex digits) and the path is rebuilt
  from the parsed values, never from the listed name, as for blob ids and `.gc` names; every other spelling stays
  foreign (unit and integration tests).
- A staging file is judged by its age only, whatever the blob's row says; the blob file beside it is never touched
  (integration test with a committed row).
- `off` does nothing, `report` logs and keeps, `delete` re-reads the age just before removal; a file written to after
  the scan is kept (hook test). A failing stat during the scan aborts the run as for blob files; a failing re-check
  or removal is logged and the other files go on.
- `OrphanStats` gained `stale_stages`; the janitor's `processed` stays `removed`, its only consumer.
- `nvenc` is refused by the shared table (`one_of(&["on", "off"])`) with its key named; the decoder's and the
  worker's own checks and `WorkerError::Nvenc` are gone; the 10 and 09 docs already say "any other value refuses the
  start".
- The NVENC probe runs once per params version under its own deadline and is proven only when each passes; it no
  longer reads `media_shared::policy::CURRENT_PARAMS_VERSION`. 10's layout entry now says what it may take from
  `policy` (plan and probe types) and what not (its decisions, its current version).
- Security quick scan: no new input from outside; logs carry ids and durations only.

Public repository: added lines scanned for addresses and secrets before the commit.
