# Batch Report

**Batch**: 224
**Tasks**: AZ-3921_macos_placeholder_tcc_spike
**Date**: 2026-12-13
**Tracker**: AZ-3921 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3921_macos_placeholder_tcc_spike | Done on macOS 26.6.2 | 14 §5, §10, §15; 14 `tests.md` IT-14-24; AZ-3919 spec; `spikes/AZ-3921_macos_placeholder_tcc.md` | none: a measurement (no code) | gaps below |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 safe calls on dataless files | Pass | only `read` with materialization on downloads; spike record |
| AC-2 refusal and grant | Pass for `~/Documents` | prompt, `EPERM`, grant seen 0.33 s later with no restart |
| AC-3 probe rule | Pass | 14 §5; period default changed from 10 s to 5 s; IT-14-24 names the observable |

Gaps: older macOS and Intel not run; a refusal for Desktop and Downloads not tried; taking a grant away while running
not tried; a new file can be created in a refused `~/Documents`, so only listing shows a refusal.
