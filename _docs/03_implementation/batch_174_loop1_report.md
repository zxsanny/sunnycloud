# Batch Report

**Batch**: 174
**Tasks**: AZ-3881_gate_s2_100k_files_spike
**Date**: 2026-12-10
**Tracker**: AZ-3881 → In Testing (read back after the commit)
**Last cumulative review**: batches 171-173

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3881_gate_s2_100k_files_spike | Done | docs only: spike report, 14 description, R27, E-24, specs AZ-3893 and AZ-3894 | none (measurement task) | None |

Per AC: AC-1 five measures, three runs per OS, median and worst in 14 §15 risk 1; AC-2 pass on both OSes, R27 updated; AC-3 `watch()` returns `MaxFilesWatch`, 48 of 101 sampled folders then missed changes in silence; AC-4 consequences placed on AZ-3893 (file ids from the folder listing) and AZ-3894 (drop open events, drop the partial watcher, idle CPU of rescan-only pairs). Evidence: `spikes/AZ-3881_gate_s2_100k_files.md`.

Differences from the spec: Linux ran natively on the workstation, not in C-REF (that tier is deleted); Windows ran on WIN-LAP with an administrator token, not as a standard user on WIN-VM; the limit was tested at 2,000 in a user namespace, not at the host default (501,210 here, which this tree does not reach).

## Code Review Verdict: PASS

No code in the diff. The probe was throwaway and is deleted, as are its files on the laptop; the C++ build tools and Rust 1.97.1 stay there for the next Windows tasks.

## Test Suite

Not run: no application source changed.

## Discovered during implementation

| Finding | Spec ref | Proposed handling | Clear? |
|---|---|---|---|
| A scan triggers the Linux watcher itself (inotify open events) | AZ-3894 | constraint and AC-9 added there | clear |
| One open per file for the id breaks the 1 % idle limit on Windows | AZ-3893 | constraint and AC-7 added there | clear |

## Commit

`[AZ-3881] Gate S2 measured: the 100,000-file budget holds`

## Next Batch: AZ-3893 (Windows file system) and AZ-3894 (watcher, scanner); the Windows spikes AZ-3883, AZ-3884, AZ-3886
