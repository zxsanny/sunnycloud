---
loop: 1
branch: dev
---
# Spike: compile only the whitelisted decoders into the decoder image's ffmpeg

**Task**: AZ-4617_decoder_compiled_decoder_whitelist_spike
**Name**: Compiled decoder whitelist spike
**Description**: Build ffmpeg 9.1 with `--disable-decoders` plus one `--enable-decoder` per entry of the codec whitelist, and measure how ffprobe and the transcode treat a stream without a compiled decoder, what that means for the S5 clip matrix and the DS-16 tricks, and the size change; recommend to the owner
**Complexity**: 2 points
**Dependencies**: None (AZ-3849 gate S5 is done)
**Component**: 10 decoder
**Tracker**: AZ-4617
**Epic**: none (backlog item `decoder-compile-only-whitelisted-decoders`, origin agent)
**Ref**: `_docs/02_task_plans/decoder-compile-only-whitelisted-decoders/queue_item.md`

## Dependencies

### Document Dependencies
- `_docs/03_implementation/spikes/AZ-3849_gate_s5_whitelists_progress_hdr.md` (findings 1 to 3, card S5-D1); `components/10_decoder/description.md` section 13.1 (the lists).

## Problem

The image's ffmpeg compiles about 500 decoders; `-codec_whitelist` (`src/decoder/src/ffprobe.rs:20`) is the only thing that keeps the rest unreachable, and every ffmpeg call must pass it. One unlisted stream (an AC-3 audio track, PGS subtitles) refuses a whole clip as `Corrupt`, even a stream the job would drop (S5 finding 3).

## Outcome

- A spike record in `_docs/03_implementation/spikes/AZ-4617_compiled_decoder_whitelist.md`: the ffprobe 9.1 behaviour for a stream without a compiled decoder, with and without `-codec_whitelist`; the same for the transcode argv; the effect on the clip matrix of `it_whitelists.rs` and on the DS-16 tricks; the size of `ffmpeg` and `ffprobe` before and after.
- A recommendation for the owner, as a decision row when it changes the image.

## Scope

### Included
- A throwaway build of ffmpeg 9.1 with the configure options of `deploy/docker/ffmpeg.configure` and the demuxers of `versions.env`, twice: as shipped, and with the decoders limited to the whitelist. SYNTHETIC clips made by the host ffmpeg.

### Excluded
- Changing `ffmpeg.configure`, the image or the runner (only after the owner's answer); real phone clips (E-31).

## Acceptance Criteria

**AC-1: Behaviour measured**
Given both builds and a clip with one stream whose decoder is not compiled (AC-3 audio, an image-based subtitle, a second unlisted video stream)
When ffprobe and the runner's transcode argv run on it, with and without `-codec_whitelist`
Then the record shows for each of the 2 x 2 x 3 runs whether it exits 0 and what the probe JSON reports for that stream

**AC-2: Matrix and tricks**
Given the passing and refused clips of `it_whitelists.rs` and the DS-16 tricks
When they run against the trimmed build
Then the record states, per clip, whether its outcome changes

**AC-3: Size**
Then the record states the size of `ffmpeg` and `ffprobe` in bytes for both builds and the difference in percent

## Constraints
The decoder never receives free-form ffmpeg arguments; DS-16 tricks stay refused.
