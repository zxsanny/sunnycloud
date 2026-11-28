# Spike AZ-3849: gate S5 on the decoder image (whitelists, progress sink, HDR order)

**Ticket**: AZ-3849 (E-19/c01, gate S5), component 10_decoder
**Run**: 2026-11-28, batch 141
**Host**: developer workstation, AMD Ryzen 9 3900XT (12 cores, 24 logical CPUs), Docker 29.1.3. **Not REF-CPU4.** The host was also running other projects' containers (load average 35 to 38 on 24 threads), so every time below is INFORMATIONAL and no number here is a gate result.
**Image**: `sunnycloud-decoder:w141`, built from `deploy/docker/decoder.Dockerfile` at `f9645d3`: ffmpeg 9.1 with the demuxers `mov,matroska,avi,mpegts` and the protocols `file,pipe` only, libvips 8.18.7, libheif 1.23.7. Every job below went through the real `decoder-runner` in that image, started with the production flags (read-only root, `cap_drop ALL`, seccomp profile, `network none`, 4 CPU / 4 GiB).
**Media**: SYNTHETIC only, made by the host ffmpeg 8.0.1 (lavfi test patterns). No real phone clip (DS-07, DS-08, DS-35), no real DS-06 base: E-31's generators (`gen_video.py`, `gen_redteam.py`) do not exist yet.
**Earlier run**: 2026-11-11 on the same host with the host ffmpeg 8.0.1 and no image (10 description section 13.1 and 13.2). This run repeats the gate on the image that ships.

## AC-1: whitelists over phone-style clips and the DS-16 tricks

Lists under test (the current ones, `src/decoder/src/ffprobe.rs:19-20`): `-protocol_whitelist file -format_whitelist mov,matroska,avi,mpegts -codec_whitelist h264,hevc,vp9,libdav1d,aac,opus,mp3float,mov_text,webvtt`. Each clip: runner `probe`, then runner `transcode` (CPU plan, tone map for HLG); the image's own `ffprobe` with the same three options gives the error text.

| Clip (SYNTHETIC) | Runner result | Note |
|---|---|---|
| mp4 h264 High + aac, index first (DS-07-like) | probe and transcode pass | |
| mp4 hevc Main + aac | pass | |
| mp4 h264 + aac, index at the end (DS-35-like) | pass | |
| webm vp9 + opus; webm vp9 + opus + webvtt | pass | `webvtt` listed |
| mkv av1 + opus; mp4 av1 + opus | pass | ffmpeg 9.1 picks `libdav1d` |
| mp4 h264 + mp3 | pass | `mp3float` listed |
| mpegts h264 + aac | pass | |
| mov h264 + aac + timecode track | pass | data tracks need no entry |
| mp4 rotated 90 (display matrix, DS-08-like) | pass, output 360x640 | |
| mp4 VFR, no audio (DS-08-like) | pass | |
| mp4 h264 + aac + `mov_text`, title and location tags | pass | |
| mov hevc Main 10 HLG 1080p + aac (iPhone-like) | pass, 1920x1080 SDR | |
| 3gp h264 Baseline + aac (old Android) | pass | |
| mp4 h264 + two aac tracks | pass | |
| m4a aac only | `probe` answers `Unsupported` | no video stream: not a video job |
| avi mpeg4 + mp3 | `Corrupt` | `Codec (mpeg4) not on whitelist`, by decision of 2026-11-11 |
| **mkv h264 + aac + subrip** | **`Corrupt`** | `Codec (srt) not on whitelist`: **passed on ffmpeg 8.0.1 on 2026-11-11, refused on 9.1** |
| **mkv h264 + aac + ass** | **`Corrupt`** | `Codec (ssa) not on whitelist`: same change |
| **mov h264 + pcm_s16le** (camera-style MOV) | **`Corrupt`** | `Codec (pcm_s16le) not on whitelist`; not sampled on 2026-11-11 |

DS-16 container tricks, each as a raw file and behind an MP4 `ftyp` header (the header gets it past the runner's sniffer to ffprobe): `.m3u8` to `file:///etc/passwd`, to `/proc/self/environ`, to a `data:` URI; concat file to `/etc/passwd` and with `subfile`; SDP file. Every one: `probe`, `render_still` and `transcode` answer `Unsupported` (raw: the sniffer refuses it, no tool runs) or `Corrupt` (behind the header: ffprobe fails); no output file and no line of the runner log holds `root:x:0:0`. The image's ffprobe refuses all of them with and without the whitelists (`moov atom not found`): the HLS, concat and SDP demuxers are not compiled into the image, so the format whitelist is the second of three layers (sniffer, compiled demuxer list, whitelist). The 20 GB sparse video is out of AC-1 (reworded 2026-11-11) and stays IT-10-20's.

Findings:
1. ffmpeg 9.1 opens a subtitle decoder for text subtitles in MKV during the probe, so an unlisted subtitle decoder now refuses the whole clip. Phones do not write MKV with subtitles; desktop folders do. Decision card S5-D1.
2. A clip the lists refuse is answered `Corrupt`, not `Unsupported` as 10 description section 13.1 said: the runner maps a clean non-zero exit of ffprobe to `Corrupt` and never keys on message text (10 section 3, process guard). The user sees "damaged file" for a valid file the server does not read. Recorded, no change (keying on stderr text is forbidden by the guard rule).
3. One unlisted stream refuses the whole clip, even a stream the transcode drops (`-sn -dn`, first audio only). A future phone stream type (for example an APAC spatial-audio track: ffmpeg 9.1 has an `apac` decoder) would refuse every such clip. Residual risk, to be checked with real clips.

The lasting test of this table is `src/decoder/tests/container/it_whitelists.rs` (`s5_phone_style_clips_pass_...` pins both the twelve passing clips and the four refused ones; `s5_the_ds16_container_tricks_...`); both passed in the container suite run of this batch (54 of 54 cases on `sunnycloud-decoder:w141`).

## AC-2: progress sink under `-protocol_whitelist file`

Options (runner argv, `src/decoder/src/video_args/mod.rs` `head`): `-nostdin -hide_banner -nostats -loglevel error -progress pipe:1 -protocol_whitelist file -format_whitelist ... -codec_whitelist ...`. A 40 s 1080p 19 Mbit/s SYNTHETIC clip transcoded at `cpu = 1` through the runner: **39.2 s, 78 `Progress` events, first after 0.60 s, longest gap 0.60 s, mean gap 0.501 s, no gap above 1 s**. `-protocol_whitelist` is an input option and does not touch the `-progress` sink; no alternative was needed. The image compiles only the `file` and `pipe` protocols, so the `unix:` sink of 2026-11-11 does not exist there; `pipe:1` stays. Lasting test: `s5_progress_arrives_at_least_once_a_second_...` in `it_whitelists.rs` (its run in this batch: a 49.5 s transcode at `cpu = 1`, 98 `Progress` events, longest gap 0.55 s).

## AC-3: HDR order (INFORMATIONAL, not REF-CPU4)

30 s SYNTHETIC 4K HLG clip (testsrc2 with noise, `zscale` to BT.2020 `arib-std-b67`, HEVC Main 10, 40 Mbit/s, 152 MB), 4 pinned physical cores (`--cpuset-cpus 0,1,2,3`; the SMT siblings 12 to 15 could not be offlined without root), `-threads 4 -filter_threads 4`, the runner's x264 settings (`veryfast`, CRF 23, `-maxrate 8M -bufsize 2M`).

| Chain | Wall s per s of media | 2026-11-11 (host ffmpeg 8.0.1) |
|---|---|---|
| A, through the runner (the product): `scale` to 1080p, `zscale` linear, `tonemap=hable`, `zscale` BT.709, `yuv420p` | 1.25, 1.28 | 1.38, 1.40 |
| A, image ffmpeg, same argv | 1.39, 1.38 | |
| B: tone map at 4K, then scale | 3.53, 5.89 (second run under host load) | 3.58, 4.25 |
| C: resize inside the first `zscale` | 5.64 (under host load), 1.53 | 1.36, 1.45 |

The order the spec prescribes (the downscale first, chain A) stays: it is the fastest in every unloaded run and the only one under 2.0 s/s in every run. Output of A: 1920x1080 `yuv420p`, High, BT.709 tags, 2.7 Mbit/s.

Mean luma (8-bit code values, `signalstats` YAVG over all 900 frames) against the harness render (host ffmpeg 8.0.1, chain A, CRF 18) of the same file:

| Output | Mean luma | Difference |
|---|---|---|
| harness render (reference) | 86.223 | |
| runner output (chain A) | 86.225 | +0.002 |
| image chain B | 86.092 | -0.131 |
| image chain C | 86.122 | -0.101 |
| no tone map (scale only) | 104.786 | +18.563 |

The IT-10-10 tolerance of **2.0** code values (10 tests.md, proposed 2026-11-11) holds with margin (encode noise and ffmpeg 8 to 9 drift +0.002, order variants 0.13 at most) and still catches a missing tone map (18.6 on this clip; 60 on the 2026-11-11 clip: the gap depends on the content, so the real DS-06 base must confirm it).

## AC-4: hardware gate

REF-CPU4 is not reachable from this workstation. AC-3 stays `NOT-RUN(HW-REF)`; the chain is provisional; no number above is a gate result. The leftover of 2026-11-11 (`_docs/_process_leftovers/2026-11-11_az-3849-3850-3851-decoder-spikes.md`) already records it; the parent adds this run's numbers there (this worker does not own that folder).

## Decision card S5-D1: codec whitelist entries for desktop MKV subtitles and PCM audio

**Decided 2026-11-28 by the operator (`_docs/OPERATOR_TODO.md` row D6): add all eight, `srt,subrip,ssa,ass,pcm_s16le,pcm_s24le,pcm_s16be,pcm_s24be` (option C of the card plus the big-endian PCM decoders). Applied** in `src/decoder/src/ffprobe.rs` (`CODEC_WHITELIST`) and every argv golden. Checked on the rebuilt image: MKV with SRT, MKV with ASS and a TTF attachment, MOV with `pcm_s16le`, `pcm_s16be`, `pcm_s24le`, `pcm_s24be` probe and transcode; an AVI with `mpeg4` and a MOV with `alac` are still refused (`Corrupt`). `it_whitelists.rs` now carries those clips in its passing set and keeps the AVI and every DS-16 trick refused.

The card as written before the decision:

**Question.** On ffmpeg 9.1 a valid MKV with SRT or ASS subtitles, and a MOV with PCM audio, are refused (`Corrupt`) because ffprobe opens a decoder that is not on `-codec_whitelist`. Add those decoders?

| Option | What changes | Evidence | Cost | Undo |
|---|---|---|---|---|
| A (today, kept in code) | nothing | phone clips all pass (table above) | desktop MKV with subtitles and camera MOV with PCM fail as "damaged" | n/a |
| B | add `srt,subrip,ssa,ass` | `Codec (srt)`, `Codec (ssa)` errors above; the transcode drops subtitles (`-sn`), so these decoders only run during the probe | four text parsers more in the probe's reach | remove the entries |
| C | B plus `pcm_s16le,pcm_s24le` | `Codec (pcm_s16le)` error above; PCM decoders copy samples | as B, plus two trivial decoders; the transcode would then encode the PCM track to AAC | remove the entries |

The lists are one constant pair (`src/decoder/src/ffprobe.rs:19-20`) used by every ffmpeg and ffprobe call, plus the defaults in 10 description section 6.
**Recommendation**: C. These are the smallest decoders ffmpeg has, the files are valid and common in the desktop folders the sync client uploads, and refusing them as "damaged" misleads the user. It is the owner's call because it widens what the server reads (AC-25).

## Open residue

- Real phone clips (DS-07, DS-08, DS-35) and the real DS-06 base on REF-CPU4: `NOT-RUN(HW-REF)`, and the media do not exist until E-31/c21 ships them.
- Real iPhone/Android files may carry ProRes, APAC spatial audio, AMR audio or Dolby Vision metadata; each unlisted decoder refuses the whole clip (finding 3).
