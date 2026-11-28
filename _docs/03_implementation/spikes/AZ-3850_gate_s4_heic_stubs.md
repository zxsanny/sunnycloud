# Spike AZ-3850: gate S4 on the decoder image (HEIC pair timing, option strings, test stubs, base files)

**Ticket**: AZ-3850 (E-19/c02, gate S4), component 10_decoder
**Run**: 2026-11-28, batch 141
**Host**: developer workstation, AMD Ryzen 9 3900XT (24 logical CPUs). **Not the gate hardware** (REF-CPU4 for AC-10 timing, `tests/environment.md`). Load average at the start of the timed run 33 (falling to 11), from other projects' work on the host: every time below is INFORMATIONAL.
**Image**: `sunnycloud-decoder:w141` (`deploy/docker/decoder.Dockerfile` at `f9645d3` plus this batch's decoder changes, none in the image path): libvips 8.18.7, libheif 1.23.7 (libde265 for HEVC), ffmpeg 9.1.
**Decoder**: the real `decoder-runner` in that image, interactive limits as in production: `--cpus 2 --memory 2g`, pinned to two physical cores (`--cpuset-cpus 0,1`), scratch on tmpfs, read-only root, `cap_drop ALL`, seccomp, `network none`. Each render is one `render_still` round trip on the socket (sniff, two `vipsheader` reads, `vips thumbnail`, two `vipsheader` reads of the result).
**Media**: SYNTHETIC DS-03-like set: 100 JPEG 4000x3000 Q85 (test pattern with noise, 2.46 MB mean) and 20 HEIC 4000x3000, HEVC grid of 512 px tiles, q 50, with a 320 px embedded thumbnail (`heif-enc -q 50 --cut-tiles 512 -t 320`, 3.09 MB mean). No real iPhone HEIC was available; `gen_photos.py` (E-31) does not exist yet.
**Earlier run**: 2026-11-11 with the host libvips 8.18.0 CLI directly (10 description section 13.7).

## AC-1: pair timing (1440 px, then 320 px)

| Set | Through the runner, pair p50 / p95 | 1440 p50 / p95 | 320 p50 / p95 | PT-10-1 target / failure | 2026-11-11 (CLI, no runner) |
|---|---|---|---|---|---|
| 100 JPEG | 0.525 s / 0.559 s | 0.416 / 0.448 | 0.107 / 0.117 | 0.6 s / 2 s | 0.37 / 0.43 |
| 20 HEIC | 1.335 s / 1.395 s | 0.808 / 0.853 | 0.529 / 0.580 | 1.5 s / 3 s | 0.99 / 1.05 |

Both sets are under their targets on this host with the runner's whole path, not only the tool. Gate numbers on REF-CPU4 and real iPhone files stay `NOT-RUN(HW-REF)`.

## AC-2: the 320 px HEIC thumb

Cost of each option with the image's own `vips` CLI (2 pinned CPUs, `VIPS_CONCURRENCY=2`, no runner), pair = 1440 render plus the 320 render:

| Option | Pair p50 / p95 | Note |
|---|---|---|
| Full decode for both sizes (the runner today) | 1.239 s / 1.429 s | |
| 320 derived from the 1440 WebP | 0.788 s / 0.853 s | needs both sizes in one job (protocol change) or runner state between jobs (against AC-71) |
| 320 from the embedded thumbnail (`vips thumbnail "<file>[thumbnail]"`) | 1.242 s / 1.383 s | took the time of a full decode: through `thumbnail` libvips 8.18.7 did not use the embedded image, so this run does not separate the option; the 2026-11-11 figure with `heifload --thumbnail` (0.71 / 0.73) stays the evidence for it |

Decision (unchanged, 10 description section 13.7 and section 4 step 3): **full decode of the HEIC for the 320 px thumb, same call as the preview.** The HEIC pair through the runner is at p95 1.395 s, under the 1.5 s target; the embedded thumbnail stays rejected (its crop and orientation are the producing app's; it did not match the full-decode render in the 2026-11-11 run); deriving from the preview stays the recorded fallback if gate S4 on REF-CPU4 shows a HEIC pair p95 above 3 s.

## AC-3: option strings on libvips 8.18.7

Argv the runner uses (`src/decoder/src/image.rs`, `thumbnail_args`): `vips thumbnail /proc/self/fd/9 result.webp[Q=80,keep=none] <edge> --height <edge> --size down --export-profile srgb`, env `VIPS_CONCURRENCY=<cpu>` and, for Profile A, `VIPS_BLOCK_UNTRUSTED=1`. It is `vips thumbnail`, not `vipsthumbnail`, since AZ-3857 (the same operation; its flags are the same on 8.15 and 8.18). `--size down` is the `>` of `vipsthumbnail --size`, `--export-profile srgb` is `--output-profile srgb`.

| Input | 1440 | 320 | Output chunks | Strings of the source in the output |
|---|---|---|---|---|
| JPEG 4000x3000, EXIF orientation 6, GPS IFD, maker `SpikeMaker`, Display P3 ICC | 1080x1440 | 240x320 | `VP8 ` only | none |
| same, orientation 8 | 1080x1440 | 240x320 | `VP8 ` only | none |
| HEIC grid 512, EXIF with GPS and maker (167 bytes), P3 | 1440x1080 | 320x240 | `VP8 ` only | none |

Dimensions swap for 6 and 8; no EXIF, XMP or ICCP chunk and no maker string survive. Orientations 1 to 8 and the HEIC `irot` transform are also asserted on this image by IT-10-5 (`src/decoder/tests/container/it_media_image.rs`). No `--linear` and no `unlimited` option is passed (`thumbnail_args` golden test).

Untrusted flag on the shipped libvips 8.18.7: `VIPS_BLOCK_UNTRUSTED=1 vipsheader <heic>` loads the HEIC (`heifload`, exit 0), as on 8.18.0. Decision card S4-D1.

libheif 1.23.7 compiled limits (source of the build stage, `libheif/security_limits.cc`): `max_image_size_pixels = 32768 * 32768`, `max_number_of_tiles = 4096 * 4096`, `max_items = 1000`, `max_color_profile_size` 100 MB, `max_memory_block_size` 4 GB; the runner passes no option that lifts them. A HEIC whose `ispe` says 20000x20000 (400 MP) is answered `LimitExceeded{pixels}` from the header by the runner's own `photo_max_pixels` (250 MP), before libheif's limit (1.07 G pixels) is reached. With the runner's limit raised to 2 G pixels, the same file and a 40000x40000 one are `Corrupt` (the patched header no longer matches the tile data), so this run does not show libheif's own refusal; its value is read from the source.

## AC-4: test-stubs mechanism (G-10-1)

Decided on 2026-11-11 and built since AZ-3865: target `test-stubs` of `deploy/docker/decoder.Dockerfile` (`FEATURES=test-freeze`, label `org.sunnycloud.variant=test-stubs`), one compiled stub `decoder-test-stub` (`src/decoder/stub/`) in place of `ffmpeg`, `ffprobe`, `vips`, `vipsheader` and `vipsthumbnail` (real tools kept as `<name>.real`), markers in a JPEG COM segment or an MP4 `free` box. The release-image check is `scripts/ci/check-decoder-image.sh` `no-test-hooks`: no `decoder-test-stub` and no `*.real` in the export listing, media tool hashes equal to the build manifest, no `SCSTUB1` or `test_freeze_main_loop` in `strings`, no `test_freeze` in `nm`, no variant label. `_docs/02_document/tests/spec-gaps.md` G-10-1 already reads "RESOLVED ... E-19/c15 builds it"; the 10 description section 13.4 now names `vips` as the fifth replaced tool. This run built `sunnycloud-decoder:w141-test` from that target and ran the stub cases of the container suite on it.

## AC-5: 30 s base files (G-10-3)

The requirement on E-31/c21 stands as written in 10 description section 13.5 (`clip-1080-sdr.base30.mp4`, `clip-4k-hlg.base30.mp4`, manifest fields `path`, `duration_ms`, `size_bytes`, `sha256`, stream facts, `base_file` and `loops` on the loop files). `gen_video.py` does not exist in the repository yet, so G-10-3 stays open (`spec-gaps.md` G-10-3 points to section 13.5).

## Decision card S4-D1: Profile B for HEIC

**Decided 2026-11-28 by the operator (`_docs/OPERATOR_TODO.md` row D5): one profile. Applied**: every photo, HEIC and AVIF included, runs `vips` and `vipsheader` with `VIPS_CONCURRENCY` and `VIPS_BLOCK_UNTRUSTED=1`; `Profile` is gone from `src/decoder/src/sniff.rs` (the sniffer reports only the format) and `src/decoder/src/image.rs` (`vips_env`). Background (independent check): libvips 8.18.6 and later tag `heifload` untrusted only when built against a libheif before 1.23.2 (upstream commit 426af3f442, ChangeLog "heifload: tag as UNTRUSTED for libheif before 1.23.2"), so the flag is libvips' signal for a vulnerable libheif; the shipped libheif is 1.23.7, and `vips -l` in the image lists `heifload` neither untrusted nor blocked. `scripts/ci/check-decoder-image.sh` now also fails `libvips-loaders` when a required loader shows `untrusted` or `blocked` in `vips -l` (so the check does not depend on the image's own `ENV VIPS_BLOCK_UNTRUSTED=1`; the runner sets the variable for each child anyway), and requires libheif 1.23.2 or later (`LIBHEIF_MIN`); it already decoded a HEIC with the block on. Note on the "unset" rows of this record: `docker run --env VIPS_BLOCK_UNTRUSTED=` sets the variable to an empty value, which libvips also treats as set (`vips -l` shows `blocked` for csvload, rawload and vipsload either way), so both rows ran with blocking on; the conclusion (a HEIC loads under the block) is unchanged.

The card as written before the decision:

**Question.** Profile B runs `heifload` with `VIPS_BLOCK_UNTRUSTED` unset, on the premise that libvips flags `heifload` untrusted. On the shipped libvips 8.18.7 it does not: the HEIC loads with the variable set. 10 description section 4 step 1 says this check decides. Make HEIC run under Profile A too?

| Option | Evidence | Cost | Undo |
|---|---|---|---|
| A (today, kept in code): HEIC without the variable | `src/decoder/src/image.rs` `vips_env`; ST-10-2 and 10 tests.md expect it unset for HEIC | any loader libvips flags untrusted is reachable for a file the sniffer took for HEIF; in this image the loaders are csv, heif, jpeg, matrix, gif (nsgif), png, raw, vips, webp | n/a |
| B: one profile, the variable set for every image | `VIPS_BLOCK_UNTRUSTED=1 vipsheader <heic>`: exit 0, 4000x3000 `heifload` (this run); same on 8.18.0 (2026-11-11) | a libvips bump that flags `heifload` would refuse every HEIC; `check-decoder-image.sh` `heic-hevc-decode` already decodes its HEIC sample with the variable set (the image's `ENV` sets `VIPS_BLOCK_UNTRUSTED=1`), so such a bump fails the image build first; ST-10-2's expectation changes | `vips_env` and two docs |

**Recommendation**: B. It removes a branch, blocks more, and the shipped library already behaves that way; the image check already fails on a libvips that flags `heifload`. The owner decides because ST-10-2 states the environment contract.
