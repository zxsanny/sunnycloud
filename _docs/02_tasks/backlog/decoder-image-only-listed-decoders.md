---
kind: queue-item
order: 450
source: spike AZ-4617 (`_docs/03_implementation/spikes/AZ-4617_compiled_decoder_whitelist.md`), owner decision D37 A (2026-12-12)
origin: operator
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-12-12
scanned: 2026-12-12
---
# The decoder image compiles only the 17 listed decoders

## Problem
The image's ffmpeg carries 517 decoders and `-codec_whitelist` alone keeps 500 of them out of reach; a clip with an
extra stream the server drops (a second AC-3 or FLAC track, a cover picture) fails as `Corrupt`. Owner decision D37: A.

## Outcome
- `FFMPEG_DECODERS` in `deploy/docker/versions.env` (configure names: `movtext` for `mov_text`), expanded in
  `decoder.Dockerfile` as `FFMPEG_DEMUXERS` is, `--disable-decoders` in `ffmpeg.configure`; the image build fails when
  `ffmpeg -decoders` does not list exactly those 17. `-codec_whitelist` stays.
- `parse_probe` (`src/decoder/src/ffprobe.rs:89`) answers `Unsupported` when the kept video or the first audio stream has
  a codec the image cannot decode (a list beside `CODEC_WHITELIST`: video `h264,hevc,vp9,av1`; audio
  `aac,opus,mp3,pcm_s16le,pcm_s24le,pcm_s16be,pcm_s24be`), with a unit test.
- The kept video is mapped with `0:V:0` in `video_args/mod.rs:59` and `poster.rs:71` (argv goldens updated).
- Docs: 10 description section 13.1 and lines 59, 91, 156; 10 `tests.md:194` (`Corrupt` becomes `Unsupported`);
  `deployment/containerization.md:80`.

## Code sections
`deploy/docker/ffmpeg.configure`, `deploy/docker/decoder.Dockerfile`, `deploy/docker/versions.env`,
`src/decoder/src/ffprobe.rs`, `src/decoder/src/video_args/mod.rs`, `src/decoder/src/poster.rs`.

## Acceptance checks
The rebuilt image lists 17 decoders; the it_whitelists container suite passes unchanged (it accepts `Corrupt` or
`Unsupported` for the refused clips); `parse_probe` refuses an `ac3` first audio and an `mpeg4` video as `Unsupported`
and accepts an `ac3` second audio.

## Needs
none
