# Batch Report

**Batch**: 207
**Tasks**: AZ-4617_decoder_compiled_decoder_whitelist_spike
**Date**: 2026-12-12
**Tracker**: AZ-4617 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4617_decoder_compiled_decoder_whitelist_spike | Done (spike) | `_docs/03_implementation/spikes/AZ-4617_compiled_decoder_whitelist.md` (new); no source changed | 140 runs on a throwaway ffmpeg 9.1 image (not kept) | `mov_text` is `movtext` to configure |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 behaviour measured | Pass | Six clips with one stream without a compiled decoder, 4 runs each: ffprobe exits 0 and names the stream; the encode fails only for a kept stream. The image-based subtitle case could not be made with the host ffmpeg (recorded) |
| AC-2 matrix and tricks | Pass | 18 passing clips unchanged; the refused AVI fails at the encode instead of the probe; 10 DS-16 tricks refused identically |
| AC-3 size | Pass | ffmpeg -27.2 %, ffprobe -27.5 %, -16.2 MB together |

Recommendation to the owner: decision D37 (`_docs/OPERATOR_TODO.md`). No code review: the batch changed no source.
