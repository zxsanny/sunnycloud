---
loop: 46
branch: loop/46-zip-dragdrop-mts
---
# Play MTS camcorder videos

**Task**: AZ-4931_play_mts_videos
**Name**: Play MTS camcorder videos
**Description**: A camcorder clip (.mts, .m2ts, .ts) gets a thumbnail and plays on the page like any other video.
**Complexity**: 3 points
**Dependencies**: None
**Component**: 10 decoder, 08 media_jobs, 03 transfer
**Tracker**: AZ-4931
**Epic**: none

## Problem
The server did not know MPEG transport streams, so a camcorder clip had no type, no thumbnail and no playable copy (owner, 2026-12-27: "Make possible to play MTS files").

## Acceptance Criteria
**AC-1**: A transport stream with packets of 188 or 192 bytes is typed `video/mp2t` from its bytes, whatever its name.
**AC-2**: It gets a poster and an MP4 copy, with sound for AC-3 and for the uncompressed sound of Blu-ray and AVCHD.
**AC-3**: Interlaced pictures come out without comb lines; progressive video is unchanged.
**AC-4**: Clips stored before this change get their thumbnail and MP4 without a new upload. Files in a vault are not touched.
**AC-5**: Thumbnails and MP4s that exist stay valid.

## Decisions
D1 and D2 in `_docs/02_task_plans/zip-dragdrop-mts/decisions.md`.

## Flagged concerns
| concern | tag |
|---------|-----|
| Three more ffmpeg decoders (`pcm_bluray`, `ac3`, `pgssub`) read bytes that anyone can upload | revisit-security |

## Out of scope
Joining the parts of one long recording, AVCHD folder structures, choosing between several sound tracks, showing the subtitles.
