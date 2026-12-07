# Staged blob files left by a crash are removed by the orphan sweeper

**Task**: AZ-4564_stale_staged_blob_files_swept
**Name**: Staged blob files left by a crash are removed by the orphan sweeper
**Description**: Staged blob files left by a crash are removed by the orphan sweeper
**Complexity**: 3 points
**Dependencies**: AZ-4513, AZ-4515
**Component**: 04 blobstore
**Tracker**: AZ-4564
**Epic**: AZ-3627
**Ref**: backlog `staged-blob-files-left-by-a-crash`

The Problem, Outcome and Code sections below are the backlog item's own; the acceptance checks are this task's ACs.

## Acceptance checks
- AC-1: a staging name `<id>.stage-<16 lowercase hex>` in its own prefix folder whose file is older than `orphan_sweep_age` is removed in `delete` mode and counted in the run's stats; in `report` mode it is logged and kept; in `off` mode nothing happens.
- AC-2: a staging file not older than the age (an offer still writing) is kept; its age is re-checked just before removal.
- AC-3: a staging name with the wrong prefix, a wrong suffix length or upper-case hex stays foreign (counted, never removed); `<id>.gc` and blob files are handled as before.
- AC-4: AZ-4521 (data-server wiring) names this sweep for the data server's volume.

## From backlog `staged-blob-files-left-by-a-crash`


An offer stages its candidate as `<id>.stage-<16 hex>` beside the blob file (`src/components/04_blobstore/src/stored/stage.rs`).
A failed or cancelled offer removes it (`StageCleanup`), but a process killed mid-transfer leaves it. It is never read as
the blob; the orphan sweeper only counts it as a foreign name, so its space stays used. On a data server copying large
files across restarts this can add up. Fix: the orphan sweeper (or the start of the data-server role) removes staging
names older than a bound, re-checking that no offer for that blob is running.
