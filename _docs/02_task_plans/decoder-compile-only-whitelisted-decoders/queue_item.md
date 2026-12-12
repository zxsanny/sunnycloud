---
kind: queue-item
order: 500
source: found in batch 141 (AZ-3849 S5-D1 second opinion, option D)
origin: agent
severity: medium
depends_on: []
status: claimed
loop: 1
blocked_on:
created: 2026-11-28
scanned: 2026-12-07
---
# Spike: compile only the whitelisted decoders into the decoder image's ffmpeg

## Problem
The image's ffmpeg compiles about 500 decoders; `-codec_whitelist` (`src/decoder/src/ffprobe.rs:20`) is the only thing that keeps the rest unreachable, and every ffmpeg call must pass it. One unlisted stream (for example AC-3 audio or PGS subtitles) fails a whole clip as `Corrupt`, even a stream the job would drop.

## Outcome
A measured answer: with `--disable-decoders --enable-decoder=<the list>` in `deploy/docker/ffmpeg.configure`, how ffprobe 9.1 treats a stream without a decoder (skipped or fatal), what changes for clips whose first audio stream is undecodable (the failure may move from the probe to the transcode, `src/decoder/src/video.rs:9`), and whether the whitelist argument can then become a second line of defence. A recommendation for the owner.

## Code sections
`deploy/docker/ffmpeg.configure`, `deploy/docker/decoder.Dockerfile`, `src/decoder/src/ffprobe.rs`, `src/decoder/tests/container/it_whitelists.rs`, `scripts/ci/check-decoder-image.sh`.

## Acceptance checks
The spike record states the ffprobe 9.1 behaviour for a stream without a compiled decoder, the effect on the it_whitelists clip matrix and DS-16 tricks, and the image size change.

## Needs
none

## Constraints
The decoder never receives free-form ffmpeg arguments; DS-16 tricks stay refused.
