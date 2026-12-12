# Spike AZ-4617: compile only the whitelisted decoders into the decoder image's ffmpeg

Date 2026-12-12, loop 1. Backlog item `decoder-compile-only-whitelisted-decoders` (batch 141, card S5-D1 option D).
Throwaway image, not kept: Debian trixie-slim (the digest of `decoder.Dockerfile`), ffmpeg 9.1 (`versions.env` URL and
SHA-256), the options of `deploy/docker/ffmpeg.configure` and the four demuxers of `FFMPEG_DEMUXERS`, built twice:
**base** as shipped, and **trim** with `--disable-decoders` plus one `--enable-decoder` per entry of `CODEC_WHITELIST`
(`src/decoder/src/ffprobe.rs:20`). Clips are SYNTHETIC, made by the host ffmpeg 8.0.1 with the arguments of
`src/decoder/tests/container/it_whitelists.rs` plus six new ones; the DS-16 tricks are the ten of `tricks()` there.
Each clip ran 4 ways (base or trim, with or without `-codec_whitelist`; `-protocol_whitelist file` and
`-format_whitelist` always on), through `ffprobe -show_streams` and through the runner's CPU encode argv
(`video_args/mod.rs`: `-map 0:v:0 -map 0:a:0? -sn -dn`, libx264, AAC). 35 inputs, 140 runs.

## Results

**Names.** The configure name of the `mov_text` decoder is `movtext`. With `--enable-decoder=mov_text` configure only
prints `WARNING: Option --enable-decoder=mov_text did not match anything` and builds without it (16 decoders, not 17).
Every other whitelist entry is also its configure name. The base build has 517 decoders; trim has the 17 listed.

**Size (AC-3).**

| Binary | base (bytes) | trim (bytes) | change |
|---|---|---|---|
| `ffmpeg` | 29,729,184 | 21,635,360 | -27.2 % |
| `ffprobe` | 29,495,552 | 21,397,632 | -27.5 % |
| both | 59,224,736 | 43,032,992 | -16.2 MB |

**A stream without a compiled decoder (AC-1).** Exit codes as probe / encode; `wl` = `-codec_whitelist`.

| Clip | base + wl (shipped) | base, no wl | trim + wl | trim, no wl |
|---|---|---|---|---|
| mkv h264 + **ac3** (first audio) | 1 / 1 | 0 / 0 | 0 / 1 | 0 / 1 |
| mkv h264 + aac + **ac3** (second audio, dropped) | 1 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| mov h264 + **alac** (first audio) | 1 / 1 | 0 / 0 | 0 / 1 | 0 / 1 |
| mkv h264 + aac + **flac** (second audio, dropped) | 1 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| mp4 h264 + aac + **mjpeg** cover picture (second video, dropped) | 1 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| avi **mpeg4** + mp3 (first video; refused today) | 1 / 1 | 0 / 0 | 0 / 1 | 0 / 1 |

- On trim, **ffprobe never fails** for a missing decoder: it exits 0 and reports the stream with its `codec_name`
  (`ac3`, `alac`, `flac`, `mjpeg`, `mpeg4`), with and without the whitelist. A missing decoder is skipped, not fatal.
- On trim, **the encode fails only when the missing decoder is on a stream it keeps** (`0:v:0`, `0:a:0`):
  `Decoding requested, but no decoder found for: ac3`. Streams it drops no longer matter. So for those clips the failure
  moves from the probe to the transcode, as the item expected (`src/decoder/src/video.rs:9`).
- On the shipped build, the second-stream clips fail the **probe** (`Codec (ac3) not on whitelist`) and so are refused
  as `Corrupt`, although their encode would succeed (the encode column of the probe-refused rows is only reachable by
  hand). This is S5 finding 3, now measured for audio and a cover picture as well.
- On trim, the whitelist changes no result: every compiled decoder is listed. It stays useful as a second line of
  defence: if a decoder were ever compiled in without being listed, the whitelist would still refuse it.
- The image-based subtitle case could not be made: the host ffmpeg cannot render text into DVD or PGS bitmaps, and the
  attempted clip carried no subtitle stream (row dropped). Not measured; by the results above a bitmap subtitle stream,
  which the encode drops (`-sn`), would behave like the dropped second audio.

**Clip matrix and DS-16 tricks (AC-2).** The 12 passing clips and the 6 widened ones (MKV with SRT, MKV with ASS and a
font attachment, MOV with the four PCM forms) probe and encode with exit 0 in all four runs. The refused AVI (mpeg4) stays
refused on trim, but later: its probe passes and its encode fails. The ten DS-16 tricks are refused identically in all
four runs, at the demuxer (`Invalid data found when processing input`; behind an `ftyp` header `moov atom not found`),
before any decoder opens: decoders play no part in them.

## What it means for the runner

Today the runner maps a clean non-zero exit of ffprobe to `Corrupt`, and a clean non-zero exit of the encoder to
`EncoderFailed`, which the supervisor reruns once on the CPU path (`video.rs` header). The policy rules do not read the
decoder's capabilities (`src/media-shared/src/policy/rules.rs:42`, `decide`). With trim alone:

- clips with an undecodable **dropped** stream (a second audio track, a cover picture) would succeed instead of being
  shown to the user as damaged;
- clips with an undecodable **kept** stream (AC-3 or ALAC first audio, MPEG-4 Part 2 video) would run a transcode that
  fails, be rerun once on the CPU (a second failing run), and end as `EncoderFailed` instead of `Corrupt`.

The second point is avoidable without parsing ffmpeg's messages: the probe reports the codec name of every stream, so a
rule can refuse a clip whose first video or first audio codec is not in the compiled list before any encode starts.
`DecoderCapabilities` already reaches `decide` and is unused by v1 rules.

## Recommendation (for the owner, decision D37)

Compile only the listed decoders: their configure names (`movtext` for `mov_text`) as `FFMPEG_DECODERS` in
`versions.env`, expanded in `decoder.Dockerfile` as `FFMPEG_DEMUXERS` is, with `--disable-decoders` in
`ffmpeg.configure`; fail the image build when `ffmpeg -decoders` does not list exactly those 17; keep
`-codec_whitelist` as the second line. In the runner's probe (`parse_probe`, `src/decoder/src/ffprobe.rs:89`, which
already answers `Unsupported` for a clip without video at line 97), answer `Unsupported` when the kept video stream or
the first audio stream has a codec the image cannot decode, before any encode. Map the kept video stream with
`0:V:0` (attached pictures excluded) in `video_args/mod.rs:59` and `poster.rs:71`, so the encode keeps the stream the
probe checked: today both take `0:v:0`, which can be a cover picture while the probe skips cover art (`ffprobe.rs:95`).

That gives about 500 fewer decoders in reach of an uploaded file and 16 MB less in the image; clips with an extra stream
the server drops (a second audio track, a cover picture) start working; clips whose main stream cannot be decoded say
`Unsupported` instead of `Corrupt`. The policy rules and the contract stay as they are (`media_policy.md:19`: `decide`
has no refusal). Cost: three lists to keep together (configure names, decoder names, codec names), guarded by the build
check and a unit test of `parse_probe`. Undo: remove the configure lines, the build check and the probe rule.

Second opinion (Opus, read-only, 2026-12-12): agrees on the trim and the build check; it put the refusal in the probe
instead of the policy rules (no contract change), which this recommendation now follows, and found the `0:v:0` mismatch.

## Outcome

Owner decision D37, 2026-12-12: **B, the image stays as it is** (all 517 decoders compiled, `-codec_whitelist` limits them at run time). The owner first chose A, then reverted it ("Undo D37: full ffmpeg") so that videos keep showing; the trim would not have changed which videos show, and that was explained before the answer. The `0:v:0` cover-picture mismatch is not reachable while the whitelist refuses image decoders at the probe, so it needs no change.
