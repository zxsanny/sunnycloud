# Spike: compile only the whitelisted decoders into the decoder image's ffmpeg

Seeded from `queue_item.md` beside this file (loop 1, claimed 2026-12-12, AZ-4617). The decoder image's ffmpeg 9.1
compiles about 500 decoders and relies on `-codec_whitelist` alone to keep them unreachable; one unlisted stream fails a
whole clip as `Corrupt`. The spike measures what compiling only the listed decoders changes and gives the owner a
recommendation. Task spec: `_docs/02_tasks/todo/AZ-4617_decoder_compiled_decoder_whitelist_spike.md`.

## Code sections / UI locations for this loop

From the queue item: `deploy/docker/ffmpeg.configure`, `deploy/docker/decoder.Dockerfile`, `src/decoder/src/ffprobe.rs`,
`src/decoder/tests/container/it_whitelists.rs` (the item also named `scripts/ci/check-decoder-image.sh`, which does not
exist; `scripts/ci/decoder-suite.sh` runs the container suite).

## Flagged concerns

| concern | policy / owner | status | severity |
|---------|----------------|--------|----------|
| none | | | |

## Acceptance criteria

The item's acceptance check, split into AC-1 to AC-3 of the task spec (counts and byte sizes are the numeric targets).

## Expected I/O

Input: SYNTHETIC clips with one stream whose decoder is not compiled. Output: exit status and probe JSON per run, in the
spike record.
