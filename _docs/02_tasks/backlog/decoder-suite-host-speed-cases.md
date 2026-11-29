---
kind: queue-item
order: 500
source: found in batches 143-144 (AZ-3866 and AZ-4402 workers)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-11-28
scanned:
---
# Decoder cases that depend on how fast or how loaded the host is

## Problem
- `it_whitelists::s5_progress_arrives_at_least_once_a_second_through_a_transcode_of_more_than_30_seconds` (gated in
  `scripts/ci/decoder-suite.sh`) needs the test clip's transcode to take more than 30 s; on an idle zxstation it takes
  29.6-29.8 s and the case fails (also on the batch 143 images), while it passed under load. A faster CI runner fails it.
- IT-10-18(b) (`src/decoder/tests/container/it_watchdog.rs:21-28`) starts its timer before two `docker exec` calls and
  failed once at load 40-60 (6.47 s against 4.3 s).
- With `--features test-freeze`, `video_jobs::the_poster_is_the_frame_nearest_the_requested_time` and
  `video_transcode::a_short_saturating_clip_comes_out_at_most_10_mbit_and_compliant` fail under parallel load and pass alone.
- `it_media_image::it_10_4_probe_answers_photo_dimensions_from_the_header` (`it_media_image.rs:117`): the 12 MP WebP
  probe median was 51.4 ms against its 50 ms bound at load 46 (other sessions); alone 24-27 ms (batch 145).
- `it_containment::it_10_14_an_escaped_descendant_is_killed_before_the_reply_and_never_sees_the_next_job` failed once
  when host ffmpeg writing to `/tmp` hit the tmpfs quota (gotcha `tmp-is-a-shared-tmpfs-with-a-quota.md`).
- `it_metadata_bombs.rs:129-153`: a `hello` slower than 5 s after a good render is read as a restart, and the case then
  fails after 60 s with "was not restarted"; the worst case of one case (2 decoders x 2 requests x (120 s wall +
  10 s exit + 60 s restart)) is about 12.7 min, past nextest's 10 min stop (measured 3.5 min for all six).

## Outcome
The S5 case's clip is long enough (or its bound is relative to the clip) that the transcode exceeds 30 s on any host;
IT-10-18(b) times from the runner's freeze log line to the container's `FinishedAt`; the two host tests run alone
(`src/.config/nextest.toml` run-alone group), never by loosening a product bound.

## Code sections
`src/decoder/tests/container/it_whitelists.rs`, `src/decoder/tests/container/it_watchdog.rs`, `src/.config/nextest.toml`.

## Acceptance checks
The decoder suite passes on an idle host and at load 40; the two host tests pass in a full `--features test-freeze` run at load 15.

## Needs
none

## Constraints
No product bound changes (10 tests.md stays as written).
