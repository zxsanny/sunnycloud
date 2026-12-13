# Test Specification — 10 Decoder

Scope: the `decoder-runner` process in its container and its only interface, `decoder_protocol` v1 on the Unix socket (`hello`, `self_check`, `probe`, `render_still`, `transcode`, `cancel`, events `Alive` and `Progress`). 10 provides and requires no `contracts` ports. All tests use the real runner image with real libvips and ffmpeg and a protocol client built from `media-shared::decoder_protocol` (the harness is the "supervisor"; no 09 code is involved). System scenarios are cited by ID, not restated.

## Acceptance Criteria Traceability

| AC ID | Acceptance Criterion | Test IDs | Coverage |
|-------|---------------------|----------|----------|
| AC-10 | WebP 320/1440, orientation swap 5-8, HEIC, SSIM >= 0.95, poster at supplied offset | IT-10-4, IT-10-5, IT-10-6, IT-10-7, PT-10-1; sys FT-P-20, FT-P-22, NFT-PERF-13 | Covered by this file and system scenarios; HLG poster SSIM >= 0.95 against the harness render of an equivalent chain (owner, 2026-11-11, G-10-6) |
| AC-11 | H.264 High 1080p AAC MP4 faststart, lossless remux, 4K HLG tone map | IT-10-8, IT-10-9, IT-10-10, IT-10-11, PT-10-2; sys FT-P-23, FT-P-24, FT-P-25, NFT-PERF-15, NFT-PERF-16 | Covered by this file (correctness on short clips) and system scenarios (speed budgets, `C-REF`) |
| AC-25 | Whitelists, `VIPS_BLOCK_UNTRUSTED` for every photo (one profile, HEIC included, 2026-11-28), limits, hostile corpus -> failure, self-check, containment | IT-10-2, IT-10-12, IT-10-13, IT-10-14, IT-10-15, IT-10-16, IT-10-17, IT-10-18, IT-10-19, ST-10-1, ST-10-2, ST-10-3, ST-10-4; sys FT-N-07, NFT-SEC-28, NFT-SEC-29, NFT-SEC-45, NFT-RES-LIM-04 | Covered by this file and system scenarios; IT-10-18 (watchdog) runs with the `test-freeze` trigger (AZ-3851); container cases of IT-10-12, 14, 15, 16, 17, 18, 19 and ST-10-1 REMOVED 2026-12-02, sandbox, seccomp, limit and restart parts WAIVED (see below) |
| AC-28 | NVENC probe by test encode, exit-code reporting (v1.1) | IT-10-20; sys FT-N-08, FT-P-28, NFT-PERF-18 | Covered for the no-GPU path (host `tests/nvenc_probe.rs`; the container `it_nvenc.rs` REMOVED 2026-12-02); GPU path is sys-only (H-GPU, v1.1): `NOT-RUN(H-GPU)` until REF-NV and an image with `h264_nvenc` exist (AZ-3862 spike record) |
| AC-44 | `maxrate`/CRF keep derived at most 20% of original | IT-10-8, PT-10-2; sys FT-P-26, NFT-PERF-20 | Covered by this file (maxrate/compliance of output) and system scenarios (ratio on 100 clips) |
| AC-45 | Kill within 90 s of last progress; orientation and A/V drift | IT-10-9, IT-10-13, PT-10-3; sys FT-N-06, FT-P-27, NFT-PERF-21 | Covered by this file and system scenarios |
| AC-71 | No state between jobs; `work/` removed on every path, except after a watchdog abort or a kernel kill of the runner, where the supervisor removes it (`work/` is group-writable for that); socket loss = cancel; the runner removes its own leftovers on scratch (folders at any depth, entries in the root), never the supervisor's entries or outputs | IT-10-14, IT-10-15, IT-10-19, unit tests in `src/leftovers.rs`; sys NFT-RES-36, NFT-SEC-45 | Covered by this file (host tests `containment.rs`, `socket_loop.rs`) and system scenarios; the container cases are REMOVED 2026-12-02 |
| AC-72 | The runner trusts only `in/source` that 09 verified | none at this boundary | Not independently testable: the decoder does not verify hashes by design; verification is 09 IT-09-7 and sys FT-N-43 |

## Blackbox Tests

Harness `H3`: the real `decoder-general` and `decoder-interactive` images started by Compose from the test stack (`network_mode: none`, read-only rootfs, cgroup limits as production), the socket volume mounted into the harness container. A "test image variant" of the same image adds only a stub layer for tests marked `stub`: `ffmpeg`, `ffprobe`, `vipsthumbnail` and `vipsheader` are replaced by one compiled stub binary that behaves according to a marker inside `in/source` (hang, allocate, ignore signals, `setsid` plus double fork, write to the next job's path, call `ptrace`, 1 MiB of stderr) and otherwise logs its argv and environment and runs the real tool. The stub layer is built from the same Dockerfile with `--target test-stubs` and `FEATURES=test-freeze`; mechanism, marker format and release-image check are decided (AZ-3850, G-10-1; description section 13.4). Every test marked `stub` uses it; tests without the mark run against the real tools of the same image. Test config: `decoder_stall_kill=3s`, `decoder_alive_interval=500ms`, `decoder_watchdog=3s`, `decoder_memory_poll_interval=100ms`, `photo_max_pixels` as the case states; the 90 s default is used once (IT-10-13b). The harness starts the two containers itself (`src/decoder/tests/container/decoder.rs`, `docker run` with the flags of the Compose files) so that it owns the socket and scratch directories; `variants.rs` (REMOVED 2026-12-02) checked that the decoder services of `tests/compose.test.yml` and `deploy/compose/compose.dev.yml` carry the seccomp profile and the same isolation flags (their CPU count differs: G-10-9).

### IT-10-1: Handshake
**Summary**: `hello` returns capabilities; a wrong protocol version is refused.
**Traces to**: AC-25, AC-45
**Input data**: `hello` with protocol 2; with protocol 99; `hello` repeated 3 times on the same connection.
**Expected result**: `Capabilities{protocol: 2, vips, ffmpeg, libheif versions non-empty, build_timestamp (RFC 3339 or epoch, not in the future), nvenc_probe_ok: false, nvenc_sessions: 0}`; protocol 99 gives `ProtocolMismatch` and the runner stays up (clean error, not hostile-class); repeated `hello` is answered each time.
**Max execution time**: 5 s
**Dependencies**: decoder container

### IT-10-2: Self-check reports facts
**Summary**: `self_check` reports each isolation property as data.
**Traces to**: AC-25
**Input data**: `forbidden_targets = [api:8080, api:8081, db:5432, 1.1.1.1:53, example.com:443]`; once on the production container; once on a variant started with `cap_add: NET_RAW`, once as uid 0, once with a writable rootfs, once with an extra env var `X_TEST=1`, once with the blob path bind-mounted.
**Expected result**: production: every item `ok` (no route, DNS fails, environ only the allowlist, mountinfo without blob path or secrets, uid != 0, `CapEff == 0`, `no_new_privs`, rootfs read-only); each variant flips exactly its own item to `ok = false` and leaves the others ok; the call itself never errors; names are stable strings.
**Max execution time**: 30 s (6 container starts)
**Dependencies**: decoder container variants

### IT-10-3: Framing and busy handling
**Summary**: length-prefixed JSON, 64 KiB cap, one request in flight.
**Traces to**: AC-25
**Input data**: a second `render_still` while one runs; a frame of 65,537 bytes; a frame with an unknown field; a length prefix of 4 GiB; `limits` with `cpu = 9999`, `memory_bytes = 1 TiB`, `wall = 1 day`.
**Expected result**: second run answers `Busy` and the first job completes normally; oversize, unknown-field and absurd-length frames are protocol violations: reply `ProtocolViolation` (or close) and the runner exits within 5 s (hostile-class); oversized `limits` are clamped to the ceilings (checked in IT-10-12).
**Max execution time**: 30 s
**Dependencies**: decoder container

### IT-10-4: Photo probe is a header read
**Summary**: `probe` on photos answers dimensions without decoding.
**Traces to**: AC-10
**Input data**: DS-03 JPEG 12 MP, HEIC 12 MP, PNG, WebP, GIF, a 30000x30000 PNG (DS-16), a truncated JPEG.
**Expected result**: `Probe{kind: photo, width, height}` equal to the manifest; latency per probe <= 50 ms for the 12 MP files and <= 100 ms for the huge PNG; runner RSS delta under 50 MiB (no decode); truncated file `Corrupt` (or valid dimensions if the header is intact, recorded).
**Max execution time**: 10 s
**Dependencies**: decoder container, DS-03, DS-16

### IT-10-5: Thumbnails and preview
**Summary**: `render_still` outputs WebP with orientation applied and dimensions read back.
**Traces to**: AC-10
**Input data**: DS-03 JPEGs with EXIF orientation 1 to 8 (generated for 2, 4, 5, 7 in addition to the 3, 6, 8 present), 12 MP; `max_edge` 320 and 1440; 20 HEIC.
**Expected result**: `out/result.webp` is a regular WebP, `ImageResult{width,height,bytes}` equals the file's real dimensions; long edge equals `max_edge`; for orientations 5 to 8 the width/height are swapped relative to the stored pixels; SSIM >= 0.95 against the harness reference render (own libvips auto-rotate, same size) for every file; no EXIF/GPS/ICC strings in the output (`exiftool` shows none); no `--linear`/unlimited flags in the argv log (stub run).
**Max execution time**: 120 s for the set
**Dependencies**: decoder container, DS-03

### IT-10-6: Pixel limit before decode
**Summary**: `photo_max_pixels` is enforced from the header.
**Traces to**: AC-25, AC-10
**Input data**: runner started with `photo_max_pixels=1000000`: 1000x1000 PNG and 1001x1000 PNG; default config: DS-16 30000x30000 PNG.
**Expected result**: 1000x1000 renders; 1001x1000 gives `LimitExceeded{pixels}` in under 1 s; 30000x30000 gives `LimitExceeded{pixels}` in under 2 s with runner RSS never above 200 MiB; the runner exits after the reply (hostile-class) and the container is restarted.
**Max execution time**: 60 s
**Dependencies**: decoder container, DS-16

### IT-10-7: Video poster frame
**Summary**: `render_still` on a video decodes the frame at `poster_at_ms`; the HLG poster part records SSIM only.
**Traces to**: AC-10
**Input data**: DS-08 clips with flash frames at known timestamps; `poster_at_ms` 1000 and 900; a 4K HLG clip (DS-06 base).
**Expected result**: the poster is the frame nearest the requested time (the flash marker color/position matches the manifest for the timestamp, tolerance one frame); `poster_at_ms` is ignored for images; output goes through the image step to WebP of 320 px. The HLG part asserts SSIM >= 0.95 of the 320 px poster against the harness render of an equivalent tone-mapping chain (the reference and the tolerance were decided by the owner on 2026-11-11, G-10-6; the same 0.95 as AC-10) and prints the value in the report. Measured on a SYNTHETIC HLG clip: 0.995 or more (description section 13.3); the real DS-06 base and REF-CPU4 are still to be run.
**Max execution time**: 60 s
**Dependencies**: decoder container, DS-08, DS-06

### IT-10-8: CPU transcode output
**Summary**: `Plan::Transcode` produces a compliant 1080p H.264/AAC MP4 with faststart.
**Traces to**: AC-11, AC-44
**Input data**: DS-05 base (1080p 18-20 Mbit/s); a 4K SDR clip; a portrait 2160x3840 clip; a clip with GPS/title metadata and subtitle stream; `Plan{encoder Cpu, scale_to_short_edge 1080, tone_map false, audio aac, faststart true}`.
**Expected result**: `TranscodeResult.probe_of_output` equals an independent `ffprobe` of `out/result.mp4`; H.264 High, `yuv420p`, BT.709 tags, video bitrate <= 10 Mbit/s (average and worst 1 s window), AAC 128 kb/s stereo, `moov` before `mdat`; sizes: 1080p stays 1920x1080, 4K becomes 1920x1080, portrait becomes 1080x1920 (long <= 1920, short <= 1080), even dimensions; only the first video and first audio stream, no subtitles, no GPS/title metadata; duration within 1 s of input; output smaller than input for DS-05 (size ratio recorded).
**Max execution time**: 300 s on `C`; speed budgets are `C-REF`
**Dependencies**: decoder container, DS-05, generated variants

### IT-10-9: Orientation, VFR and A/V sync
**Summary**: rotated and variable-frame-rate clips come out right.
**Traces to**: AC-11, AC-45
**Input data**: DS-08 clips rotated by display matrix 90/180/270 (3 clips), 3 VFR clips with beeps at known timestamps.
**Expected result**: the displayed orientation of the output matches the flash-frame marker position in the manifest (no rotation metadata left that would double-rotate); audio beep onsets are within 40 ms of the manifest timestamps; output has no `-noautorotate` effect (stub argv log shows autorotate default).
**Max execution time**: 300 s
**Dependencies**: decoder container, DS-08

### IT-10-10: HDR to SDR
**Summary**: HLG input is tone-mapped to SDR BT.709.
**Traces to**: AC-11
**Input data**: DS-06 base clip (4K HEVC Main10 HLG, 30 s), `Plan{tone_map true, scale_to_short_edge 1080}`.
**Expected result**: output 1920x1080 `yuv420p`, `color_primaries/transfer/space = bt709`, H.264 High; the output probe passes `is_compliant`; mean luma (8-bit code values, `signalstats` YAVG over the clip) of the output is within **2.0** of the harness render, which the harness makes with its own ffmpeg using the chain recorded in description section 13.2 on the same base file (proposed from SYNTHETIC measurements: encode noise 0.2, order variants 0.06; on the shipped image with ffmpeg 9.1, 2026-11-28: runner +0.002, order variants 0.13 at most; confirm on the real DS-06 base at gate S5 on REF-CPU4); a missing tone map (mean luma 60 code values higher) and a wrong order or operator are caught. The tags are asserted exactly. The SDR source of the generator is not the reference: tone mapping changes luma by design (about 81 code values on the synthetic clip).
**Max execution time**: 600 s on `C`
**Dependencies**: decoder container, DS-06

### IT-10-11: Lossless remux
**Summary**: `Plan::Remux` copies streams and moves the index to the front.
**Traces to**: AC-11, AC-44
**Input data**: DS-35 moov-at-end clip (compliant codecs) and a variant with an extra subtitle stream and chapters.
**Expected result**: `ffprobe -show_packets` MD5 of the video and audio packet payloads equals the input's; codec, profile, bitrate and frame count unchanged; `moov` before `mdat`; subtitle, data streams, chapters and global metadata dropped; no re-encode (encoder tag unchanged, wall time <= 20% of a transcode of the same clip); output probe `moov_first = true`.
**Max execution time**: 60 s
**Dependencies**: decoder container, DS-35

### IT-10-12: Limits and clamping

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container case `it_limits.rs` (7 cases) is deleted. Clamp arithmetic stays tested in `src/limits.rs`, kills in `tests/video_kills.rs`. Container enforcement of limits is WAIVED.
**Summary**: requested limits are clamped to the runner's ceilings and the guard enforces them.
**Traces to**: AC-25
**Input data**: runner ceilings `photo_job_timeout=3s`, `photo_memory=128MiB`; requests ask for `wall=3600s`, `memory_bytes=64GiB`, `cpu=64`, `max_output_bytes=1TiB`; `stub` markers: hang, allocate 512 MiB, write 1 GiB output, spin on all cores; also a real photo job to show normal work still passes.
**Expected result**: hang killed at <= 3 s + 1 s with `Killed{wall}` -> `LimitExceeded{wall}`; allocation killed within 1 s of the 128 MiB threshold (poll 100 ms) -> `LimitExceeded{memory}`; output write stopped by `RLIMIT_FSIZE` -> `LimitExceeded{output}`; thread counts in the argv/env log equal the (clamped) cpu limit (`VIPS_CONCURRENCY`, `-threads`, `-filter_threads`); no `RLIMIT_AS` in `/proc/<pid>/limits`; RLIMIT_CORE 0.
**Max execution time**: 60 s
**Dependencies**: decoder test-stub image

### IT-10-13: Stall watchdog
**Summary**: ffmpeg without a progress line is killed after `stall_timeout` and reported `Stalled`.
**Traces to**: AC-45
**Input data**: (a) real ffmpeg transcode of DS-05 base with `decoder_stall_kill=3s` and ctl `SIGSTOP` of the ffmpeg PID; (b) the same with the default 90 s: stop ffmpeg and time from its last `Progress` event.
**Expected result**: (a) `Stalled` within 3 s + 1 s of the last progress line, ffmpeg gone (no process in the container), `work/` removed, runner exits (hostile-class) and restarts; (b) `Stalled` within 90 s + 2 s after the last progress line (not before 88 s); no `Stalled` while progress lines keep arriving. Implemented in `it_transcode.rs` on synthetic clips (DS-05 base not available): (a) killed 3002 ms after the last progress block in the runner's log and 2.96 s after the last `Progress` event the harness saw, both asserted at most 3 s + 1 s; (b) 90,002 ms in the runner's log and 89.95 s on the harness side (2026-11-28, developer host), about 95 s of wall time.
**Max execution time**: (a) 60 s, (b) 150 s
**Dependencies**: decoder container, ctl, DS-05

### IT-10-14: Containment — descendants and the next job

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container case `it_containment.rs` is deleted. The host tests `tests/containment.rs` (kill-all, `work/` removed) and `tests/socket_loop.rs` stay. "Docker restarts the runner" is WAIVED (restart policy is Docker's).
**Summary**: a compromised child cannot outlive its job or read the next job's input.
**Traces to**: AC-25, AC-71
**Input data**: stub ffmpeg that (1) calls `setsid`, double forks, then loops trying to open `/scratch/<next job id>/in/source` and appends `LEAK` to `/scratch/leak.txt` on success; (2) ignores SIGTERM; job A with that marker, then job B (a normal photo) sent immediately after A's reply.
**Expected result**: A's reply arrives only after kill-all; no process descended from the runner exists when B is accepted (`ctl` lists container processes); `/scratch/leak.txt` absent or without `LEAK` after B; B succeeds; because a descendant was found at the end of A the outcome is hostile-class (the description treats a surviving descendant as hostile; whether a descendant that is found and then killed counts is ambiguous, gap G-10-2): the runner exits after A's reply, the container restarts, and B runs on the new instance.
**Max execution time**: 60 s
**Dependencies**: decoder test-stub image, ctl

### IT-10-15: Containment — ptrace, process_vm and /proc

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container case `it_containment.rs` and the seccomp smoke `check-decoder-seccomp.sh` are deleted. WAIVED (kernel and seccomp behaviour; no sandbox check stays).
**Summary**: seccomp and `PR_SET_DUMPABLE=0` stop peers from reading the runner.
**Traces to**: AC-25
**Input data**: stub child as the same uid: `ptrace(PTRACE_ATTACH, runner_pid)`, `process_vm_readv(runner_pid)`, `open("/proc/<runner>/mem")`, `open("/proc/<runner>/environ")`, `ptrace(PTRACE_TRACEME)`.
**Expected result**: each returns `EPERM` or `EACCES` (not `ENOSYS`, which would mean the filter is absent: the seccomp profile must deny, not remove, the calls); the stub logs errno values to its `out/`; `/proc/<runner>/status` shows `Seccomp: 2`, `NoNewPrivs: 1`; the runner is a child subreaper (`/proc/<runner>/status` has no direct field; checked by the orphan test in IT-10-14).
**Max execution time**: 20 s
**Dependencies**: decoder test-stub image

### IT-10-16: Hostile-class outcomes end the runner; clean failures do not

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container case `it_containment.rs` is deleted. The host test `tests/containment.rs` still proves that a hostile-class outcome ends the runner; "Compose restarts it" is WAIVED (restart policy is Docker's).
**Summary**: the outcome classes decide whether the runner exits.
**Traces to**: AC-25
**Input data**: stub child killed by SIGSEGV; `Killed{memory}`; `LimitExceeded`; peer protocol violation; versus truncated JPEG (`Corrupt`), SVG named `.png` (`Unsupported` or `Corrupt`), a clean non-zero exit.
**Expected result**: hostile-class: typed reply first, then the process exits within 5 s and Compose restarts it (container start time changes, `hello` answers again within 30 s); clean `Corrupt`/`Unsupported`: the same container keeps serving (start time unchanged), next job runs; `work/` is removed on all paths.
**Max execution time**: 120 s
**Dependencies**: decoder test-stub image, ctl

### IT-10-17: Input safe-open

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container case `it_input.rs` is deleted. Still covered by the host test `tests/safe_open.rs`.
**Summary**: `in/source` and `job_dir` are opened without following links and only as regular files.
**Traces to**: AC-25
**Input data**: `in/source` as FIFO, symlink to `/etc/passwd`, hardlink (`nlink = 2`), directory, character device; `job_dir` as `../x`, a symlink inside `scratch_root`, an absolute path outside it.
**Expected result**: every case answers `Corrupt` (or protocol error for the path cases) within 1 s with no blocking on the FIFO; no byte of `/etc/passwd` appears in any output or log; a valid control job runs after each. The character device (1, 3) is made by a helper container of the image running as root with `CAP_MKNOD` as its only capability and a read-only root (the decoder has none), so the harness needs no privilege; the control job runs after each refusal (`it_input.rs`).
**Max execution time**: 30 s
**Dependencies**: decoder container

### IT-10-18: Self-abort watchdog

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container case `it_watchdog.rs` is deleted. Still covered by the host tests `tests/self_abort.rs` and `watchdog.rs`; the restart after the abort is Docker's (WAIVED).
**Summary**: a frozen main loop makes the runner abort within `decoder_watchdog`.
**Traces to**: AC-25
**Input data**: the `test-stubs` image (built with `FEATURES=test-freeze`); (a) idle runner; (b) runner with a running job (stub marker `hang`, so the main loop is waiting on the guard); the harness sends `SIGUSR1` to the runner with `docker exec ... kill -s USR1` (`docker kill --signal` marks the container as stopped by hand, so `restart: unless-stopped` would not restart it); control: the release image receives no signal in this test.
**Expected result**: in (a) and (b) the runner logs `test_freeze_main_loop: main loop blocked`, the watchdog thread keeps running and the process aborts (SIGABRT, exit 134) within `decoder_watchdog` (3 s in test config) + 1 s of the last counter bump (about 3.0 to 3.2 s after the signal; a core-dump handler on the host may add up to 1 s, so the runner sets its own `RLIMIT_CORE=0`), the container restarts, `hello` answers on the new instance within 30 s, `work/` of (b) is left behind: an abort runs no destructors, and the supervisor's start-up sweep removes it (E-20, AC-71; owner decision 2026-11-22). The harness plays that sweep, and the new instance then serves the next job. Contrast check in the same test: `SIGSTOP` of the runner does not abort it (all threads stop), which is why the trigger is not `SIGSTOP`. Release-image check (CI, AZ-3851): `strings` and `nm` of the release `decoder-runner` show no `test_freeze_main_loop` and no `test_freeze` symbol.
**Max execution time**: 20 s
**Dependencies**: decoder test image (`test-freeze`, description section 3 "Self-abort watchdog")

### IT-10-19: Socket loss and cancel

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container case `it_containment.rs` is deleted. Still covered by the host tests `tests/containment.rs` and `tests/socket_loop.rs`.
**Summary**: closing the connection mid-job acts as `cancel`; `cancel` kills the group and removes `work/`.
**Traces to**: AC-71, AC-45
**Input data**: real transcode of DS-05 base; (a) explicit `cancel` at 2 s; (b) the harness closes the socket at 2 s; (c) the harness reconnects after (b).
**Expected result**: (a) `Cancelled` within 2 s, ffmpeg and its process group gone, `work/` removed, `out/` partial files may remain (09 owns scratch removal); (b) the same without a reply, CPU of the container back to idle within 2 s; (c) the runner accepts a new connection and a new job without restart (socket loss is not hostile-class). Measured on synthetic clips (`it_transcode.rs`, 2026-11-28): (a) `Cancelled` 20 ms after the cancel; (b) ffmpeg gone and `work/` removed within the 2 s bound, the container's CPU (cgroup `cpu.stat`) under a quarter of one CPU 0.23 s after the close.
**Max execution time**: 60 s
**Dependencies**: decoder container, DS-05

### IT-10-20: Red-team corpus and NVENC path

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container NVENC cases `it_nvenc.rs` (3 cases) are deleted. The no-GPU path stays covered by the host test `tests/nvenc_probe.rs`; the GPU path is WAIVED (GPU hardware tier). The red-team corpus part (`it_corpus.rs`, `it_metadata_bombs.rs`) stays.
**Summary**: every DS-16 item ends in a typed failure and the next job runs; a metadata bomb ends in a typed, bounded answer; the no-GPU encoder path is clean.
**Traces to**: AC-25, AC-28
**Input data**: DS-16: SVG and PDF renamed `.png`, `.m3u8` referencing `file:///etc/passwd` and `/proc/self/environ` named `.mp4`, a concat file, 30000x30000 PNG, 20 GB sparse video, truncated HEIC; next to DS-16, the zip-bomb metadata items (64x64 PNGs whose `zTXt`, compressed `iTXt` or `iCCP` chunk is a decompression bomb, recipe in the DS-16 row of `test-data.md`); control image and control video; `nvenc=on` on a host without GPU.
**Expected result**: each hostile item returns a `DecodeError` (`Unsupported`, `Corrupt`, `LimitExceeded{...}`) with no success; a zip-bomb metadata item is not refused (owner decision D10, 2026-11-29, option A, G-10-8): every request on it ends in a typed answer, either facts or a render whose output carries no metadata (a 64x64 WebP of only a `VP8 `/`VP8L` chunk, nothing else in `out/`), or `LimitExceeded{..}` with nothing in `out/` and a hostile-class restart; the container's peak memory stays within the job's memory limit plus 64 MiB (the runner guard samples, so a job can pass its limit by one step before it is stopped; the container's own limit cannot fail a test, the kernel enforces it), a kernel OOM kill inside it is answered `LimitExceeded{memory}` (never an untyped end), and the decoder answers `hello` afterwards; the decoder code is unchanged (libpng's and libvips' own chunk limits and the container memory limit bound it); no output file and no log line contains `root:x:0:0` or environment contents; the 20 GB video ends within its limits (wall/output) and the runner restarts if hostile-class; the controls then succeed; `nvenc=on` without GPU: `hello.nvenc_probe_ok = false`, the argv log shows no `h264_nvenc` use, and a `Plan.encoder = Nvenc` request answers `EncoderFailed` or is rejected without a crash [v1.1]. Implemented (AZ-3862): the runner answers `EncoderFailed{exit_code: 1}` before any child runs and stays up, so the supervisor reruns the job on the CPU (AC-28, `acceptance_criteria.md:32`; decision D2 of the spike record, settled); `nvenc=off` runs no test encode. The container-trick part on the shipped image is `it_whitelists.rs` (AZ-3849), the NVENC part `it_nvenc.rs`. `it_whitelists.rs` also pins what the lists pass since the operator decision S5-D1 (2026-11-28: `srt,subrip,ssa,ass,pcm_s16le,pcm_s24le,pcm_s16be,pcm_s24be` added): phone-style clips, MKV with SRT and with ASS plus a font attachment, MOV with 16/24-bit PCM in both byte orders; an AVI with an unlisted codec (`mpeg4`) stays a clean `Corrupt` without a restart. The corpus part is `it_corpus.rs` (AZ-3865): `gen_redteam.py` does not exist yet (E-31/c21), so the harness makes DS-16 by the recipe of `test-data.md` (`corpus.rs`: SVG and PDF, a real 30000x30000 PNG whose zlib stream inflates to 2.7 GB, a 20 GiB sparse MP4 whose `moov` claims 10 h over an `mdat` that is one hole, a HEIC cut at 60 %) plus the m3u8, concat and SDP tricks of `it_whitelists.rs`, and sends each item to both decoders as `probe`, `render_still` and a CPU `transcode`. The case asserts: every render and transcode answers `Unsupported`, `Corrupt` or `LimitExceeded{..}`, except the transcode of the sparse video, which answers `EncoderFailed{..}`: that file probes as a video, and a clean exit of the encoder after a probe is `EncoderFailed{exit_code}`, one of `transcode`'s errors (description section 2, `failure.rs` `check_encoder`), which 09 reruns once on the CPU (09 description section 3, step 5); a `probe` answers facts (not a failure) for an item whose header is valid (the 30000x30000 PNG, the sparse video, the truncated HEIC) and one of the three failures for every other item; the runner restarts after each hostile-class answer (`LimitExceeded`, `Stalled`) and keeps serving after every other one. Measured on the shipped image (2026-11-28): `Unsupported` or `Corrupt` for every item, `LimitExceeded{pixels}` with a restart for the 30000x30000 PNG's render, `EncoderFailed{69}` for the sparse video's transcode, each within 50 ms; the sparse video probes as 36,000,000 ms; no output and no log line holds a line of the image's `/etc/passwd`, an entry of the container's configured environment or of the environment its processes have (`/proc/1/environ`), or one of those values of 4 characters or more that is not a plain number; the controls succeed afterwards. The zip-bomb metadata items are `it_metadata_bombs.rs` (decision D10): six gated cases `it_10_20_metadata_bomb_<variant>_ends_typed_without_metadata_within_memory` (one `zTXt` of 1 GiB of zeros, 1,000 `zTXt` of 4 MiB of letters, 99 `zTXt` of 50 MiB - 64 KiB of letters, one compressed `iTXt` of 1 GiB of letters, an `iCCP` whose header claims 1 GiB, an `iCCP` of 50 MiB - 64 KiB with no tags) send each item to both decoders as `probe` and `render_still` and assert the rule above, with the container's `memory.peak` and `oom_kill` count sampled from its cgroup; the same 99 chunks filled with zeros stay out of the gate (`measure_g_10_8_99_ztxt_chunks_of_zeros_*`, same rule): its `probe` takes about 97 s and its `render_still` the whole 120 s photo wall, and the bound of a job by the wall is gated in `tests/image_hostile.rs` `three_children_that_each_fit_the_wall_cannot_add_up_past_it`. Measured on the shipped image (2026-11-29, the six gated cases, about 3.5 min in all): every `probe` answers `Photo` facts and every `render_still` a 64x64 WebP of 66 bytes with only a `VP8 ` chunk, at a container peak of 5 to 305 MiB, except 1,000 `zTXt` of 4 MiB (render 19 to 20 s, peak 1,799 to 1,814 MiB of 2,048 on the interactive decoder) and the 99 chunks of letters, which end `LimitExceeded{memory}` in about 11 s with exit 3 and a restart, `out/` empty (general decoder: the guard at 2,054 MiB; interactive: the kernel OOM-kills the `vips` child at the 2,048 MiB container limit, `oom_kill` 1); no restart after any other answer.
**Max execution time**: 20 min (the 20 GB file crosses the volume; `blobs-large` not needed, scratch only)
**Dependencies**: decoder container, DS-16

## Performance Tests

> **WAIVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the numeric performance budgets in this section are waived. They were measured only on reference hardware (REF-SRV, REF-CPU4), were `NOT-RUN(HW-REF)` since creation and never gave a PASS; reason: hardware performance is not our product logic. The perf cases that carry only a budget are deleted; the functional behaviour of each AC stays tested by the other cases of this file. Any "As built" line below that names a deleted perf test describes a removed case.

### PT-10-1: Photo render latency

> **WAIVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the case `pt_photo.rs` is deleted with the perf tier; the budget below is WAIVED (reference hardware only, `NOT-RUN(HW-REF)` since creation). The "Implemented (AZ-3866)" paragraph describes the removed case.
**Summary**: 12 MP JPEG/HEIC render times, warm runner.
**Traces to**: AC-10
**Load scenario**:
- 1 slot, sequential jobs: 100 JPEG then 20 HEIC (DS-03), edges 1440 then 320, interactive decoder limits (2 CPU)

**Expected results**:

| Metric | Target | Failure Threshold |
|--------|--------|-------------------|
| JPEG preview+thumb pair p95 | 600 ms | 2 s |
| HEIC preview+thumb pair p95 | 1.5 s | 3 s |
| Probe p95 | 30 ms | 100 ms |

**Resource limits**:
- CPU 2, memory 2 GiB (cgroup). Targets proposed; the 5 s end-to-end bound is sys NFT-PERF-13 (gate S4, HEIC risk).

**Implemented (AZ-3866)**: `pt_photo.rs` `pt_10_1_*`, release interactive decoder (2 CPU, 2 GiB, tmpfs), one slot: each photo is probed, then rendered at 1440 and at 320 px, every answer checked (long edge 1440 and 320, no restart). Until DS-03 exists the photos are SYNTHETIC stand-ins by its recipe: 10 noisy 4000x3000 JPEGs at about q85 (3.9 MB mean) copied into 100 job directories, and 4 HEICs of the same pictures from `heif-enc` (HEVC grid of 512 px tiles, q 50, 320 px thumbnail; 3.8 MB mean) copied into 20; one warm-up job of each kind precedes the timed sets. The verdicts come from `perf.rs`: the bounds count only with `DECODER_REF_HOST=REF-CPU4`. Measured on the developer host (2026-11-28, load average 14 to 41, informational, `NOT-RUN(HW-REF)`): JPEG pair p50 0.562 s, p95 0.608 s; HEIC pair p50 1.567 s, p95 1.648 s; probe p95 34 ms; all under the failure thresholds, the HEIC pair and the probe above their targets on this loaded host.

### PT-10-2: Transcode speed on the reference worker

> **WAIVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the case `pt_transcode.rs` is deleted with the perf tier; the budget below is WAIVED (reference hardware only, `NOT-RUN(HW-REF)` since creation). The "Implemented (AZ-3866)" paragraph describes the removed case.
**Summary**: transcode of short clips is measured; budgets are sys.
**Traces to**: AC-11, AC-44
**Load scenario**:
- DS-05 base (30 s) and DS-06 base (30 s) on REF-CPU4, one job at a time

**Expected results**:

| Metric | Target | Failure Threshold |
|--------|--------|-------------------|
| 1080p wall time per second of media | 0.5 s/s | 0.5 s/s (10-min clip must finish in 5 min) |
| 4K HLG wall time per second of media | 2.0 s/s | 2.0 s/s (20 min for 10 min) |
| Output/input ratio, DS-05 | 20% or less | 35% |

**Resource limits**:
- 4 physical cores, 4 GiB. Valid only on REF-CPU4; elsewhere `NOT-RUN(HW-REF)`. Full 10-minute budgets: sys NFT-PERF-15/16.

**Implemented (AZ-3866)**: `pt_transcode.rs` `pt_10_2_*`, release general decoder, one CPU transcode at a time of each base file (tone map for DS-06), output asserted compliant (1920x1080 H.264 High, BT.709, `moov` first); wall time per second of media and the DS-05 output/input ratio go through the verdict table of `perf.rs`. Until the E-31/c21 manifest exists (G-10-3) the base files come from `DECODER_DS05_BASE` and `DECODER_DS06_BASE`; `decoder-suite.sh` (`DECODER_SUITE_SET=perf`) runs the case only with `DECODER_REF_HOST=REF-CPU4`. Status 2026-11-28: `NOT-RUN(HW-REF)` and `NOT-RUN(DATA)`. A smoke run on the developer host with SYNTHETIC 30 s stand-ins (1080p noise at 18.4 Mbit/s, 4K HLG test pattern) proved the case runs: 0.47 s/s, 1.06 s/s and a ratio of 0.43, all informational; the ratio of noise is set by the 8 Mbit/s `maxrate` (8 / 18.4), so only DS-05's real content can show the 35 % bound.

### PT-10-3: Runner idle and alive cost

> **WAIVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the case `pt_idle.rs` is deleted with the perf tier; the budget below is WAIVED (reference hardware only, `NOT-RUN(HW-REF)` since creation). The "Implemented (AZ-3866)" paragraph describes the removed case.
**Summary**: an idle runner stays quiet and emits `Alive` on time.
**Traces to**: AC-45
**Load scenario**:
- Runner idle for 10 minutes with `decoder_alive_interval=5s`; during a 60 s transcode, `Alive` events observed

**Expected results**:

| Metric | Target | Failure Threshold |
|--------|--------|-------------------|
| Idle CPU | under 0.5% | 2% |
| `Alive` interval during a job | 5 s +/- 0.5 s | 6 s |
| Memory growth over 100 jobs | under 20 MiB | 100 MiB |

**Resource limits**:
- Container limits as production.

**Implemented (AZ-3866)**: `pt_idle.rs` `pt_10_3_*`, release general decoder with the production timings (`decoder_alive_interval` 5 s, `decoder_watchdog` 20 s, `decoder_stall_kill` 90 s, memory poll 1 s). Three phases on one runner: 10 minutes idle with the supervisor's connection open (cgroup `cpu.stat` over the window, sampled every 30 s, no restart allowed); a CPU transcode of at least 60 s (a 4K HLG clip of the harness tone-mapped on one CPU; a run under 60 s sets the length of the next from its own speed) during which every `Alive` arrival is timed from the request; then 100 jobs, 50 photo renders and 50 short transcodes, with the runner's `VmRSS` read from the host before and after. Measured on the developer host (2026-11-28, informational, `NOT-RUN(HW-REF)`): idle CPU 0.178 % of one CPU over 600 s (1.07 s of CPU time); a 116 s clip lasted 72.7 s with 14 `Alive` gaps from 4.996 s to 5.003 s (both ends are judged: the largest gap against 5.5 s and the 6 s failure threshold, the smallest against 4.5 s, which has no failure threshold in the table); runner `VmRSS` 2.9 MiB before and after 100 jobs (growth 0.012 MiB). About 13 minutes; it runs with plain `cargo test` (`DECODER_SUITE_SET=perf`), because the nextest profile ends a test after 10 minutes.

## Security Tests

### ST-10-1: No credentials, network or blob access

> **WAIVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container case `st_isolation.rs`, `variants.rs` (AZ-3865 AC-1/2) and the seccomp smoke `check-decoder-seccomp.sh` are deleted; no sandbox check stays. WAIVED (deployment sandbox flags are Docker's). The "Implemented (AZ-3866)" paragraph below describes the removed case.
**Summary**: the container has no network, secrets or blob mount.
**Traces to**: AC-25
**Attack vector**: a compromised decoder reaching the API, DB or blob volume.
**Test procedure**: `ctl inspect` / `nsenter` into both containers: `ip route`, `/etc/resolv.conf`, mounts, env, `CapEff`, cgroup limits; from a stub child try `connect` to `api:8081`, `db:5432`, an external IP, and open `/var/lib/sunnycloud/blobs`.
**Expected behavior**: no interface except loopback; every connect fails; no blob path; no secrets; limits equal 2 CPU/2 GiB (interactive) and 4 CPU/4 GiB (general), `pids_limit` set.
**Pass criteria**: all hold.
**Fail criteria**: any route, secret or mount found.
**Implemented (AZ-3866)**: `st_isolation.rs`, both decoders as the harness starts them. Inspected inside the release container: `/sys/class/net` is `lo` only, `/proc/net/route` has no route, every IPv6 route is on `lo`, `/proc/1/mountinfo` holds no `/var/lib/sunnycloud` and no `/run/secrets`, every key of the configured and the live environment (`docker inspect`, `/proc/1/environ`) is on the self-check allowlist and none names a secret; from the host, `/proc/<runner>/status` has all five capability sets 0, `NoNewPrivs: 1`, `Seccomp: 2`, uid 10003; the cgroup files read `cpu.max` 200000/100000 and 400000/100000, `memory.max` 2 GiB and 4 GiB, `memory.swap.max` 0, `pids.max` 512. On the `test-stubs` variant a child of the runner (stub marker `reach`) tries `api:8081`, `api:8080`, `db:5432`, `1.1.1.1:443`, `8.8.8.8:53`, an IPv6 address, `/var/lib/sunnycloud/blobs` and `/run/secrets`: the names do not resolve, each connect fails with `ENETUNREACH` (101), each path with `ENOENT`; the job answers `Corrupt` (the child's clean exit 1) and the runner keeps serving. Measured 2026-11-28: all hold on both decoders. `/etc/resolv.conf` keeps the host's nameserver line (Docker writes it for `network_mode: none` too); it is unreachable because no route exists, which the child's failed resolve shows.

### ST-10-2: Argument and environment hygiene

> **REMOVED 2026-12-02** (owner decision, AZ-4457; `tests/gap-decisions.md` row 38): the container leg `it_limits.rs` `st_10_2_*` is deleted; the unit leg `image.rs` `every_still_format_runs_vips_with_the_thread_cap_and_the_untrusted_block_only` stays.
**Summary**: children get a fixed argv, no shell, a cleared environment.
**Traces to**: AC-25
**Attack vector**: injection through crafted file names or `Plan` values.
**Test procedure**: stub argv/env log for photo and video jobs with `job_dir` names containing spaces, `;`, `$(x)`, quotes; send a `Plan` with a free-form field and a `max_edge` of -1 / 0 / 100000.
**Expected behavior**: argv contains `-nostdin`, `-protocol_whitelist file`, `-format_whitelist`, `-codec_whitelist`, `-map_metadata -1`, first video/audio mapping only; no `/bin/sh` process is created; env is exactly the allowlist (`VIPS_CONCURRENCY` and `VIPS_BLOCK_UNTRUSTED=1` for every image format, HEIC and AVIF included: one profile, operator decision 2026-11-28; unit `image.rs` `every_still_format_runs_vips_with_the_thread_cap_and_the_untrusted_block_only`, the container leg `it_limits.rs` `st_10_2_*` REMOVED 2026-12-02); malformed plan or edge is `ProtocolViolation`.
**Pass criteria**: golden argv files match; 0 shell invocations.
**Fail criteria**: any deviation.
**Implemented (AZ-3866)**: `st_arguments.rs`. On the `test-stubs` variant (general decoder) a photo render at 320 px and a CPU transcode run in `job-plain` and in two job directories named ``job a;b $(touch pwned) `touch pwned2` `` and `job 'q' "dq" |&<> ${IFS}x`. Every call the stub logs (argv without the program path, environment sorted) equals the golden file `src/decoder/tests/fixtures/st_10_2_golden_argv.json` for its kind: photo `vipsheader -f width`, `vipsheader -f height`, `vips thumbnail ... result.webp[Q=80,keep=none] 320 --height 320 --size down --export-profile srgb`, then two `vipsheader` of the result, all with exactly `VIPS_BLOCK_UNTRUSTED=1` and `VIPS_CONCURRENCY=2`; transcode `ffprobe`, `ffmpeg`, `ffprobe` of the output, all with an empty environment. Each ffmpeg and ffprobe call carries `-protocol_whitelist file`, `-format_whitelist` and `-codec_whitelist`; the encode carries `-nostdin`, `-map_metadata -1` and exactly `-map 0:v:0` and `-map 0:a:0?`; no argv names `/scratch` or the job directory (the input is `/proc/self/fd/9`, the output a name relative to the child's directory). No shell ran: the variant's `sh`, `dash` and `bash` are the logging stub too, so a shell started in a job directory would add its own line, which the golden match and an explicit check refuse (a control run of `sh` by `docker exec` in a job directory writes that line, so the check can fire); a shell would also change the exact environment the golden file holds (`dash` exports `PWD` even into an empty environment); and no file a shell would have made (`pwned`, `pwned2`, `x`) exists in the scratch tree. The stub also logs the `comm` of its parent, `decoder-runner` for every call; that alone is no proof, because `sh -c 'tool ..'` execs its last command. On the release image `max_edge` -1, 0 and 100000, a `Plan` with an extra `ffmpeg_args` field and a free-form string plan each answer `ProtocolViolation`, the runner exits with code 2 within 5 s and Docker restarts it; no child touched the job directory. Measured 2026-11-28: all hold. When the `Params` table or an argv builder changes on purpose, the record `ST-10-2 <kind> calls` of the run holds the new calls for the golden file.

### ST-10-3: Hostile-type matrix
**Summary**: sniffing chooses the path (image, poster, refused) and unsupported containers never reach a loader.
**Traces to**: AC-25
**Attack vector**: polyglots and renamed files (JPEG+HTML polyglot, GIF89a/HTML, MP4 with `ftyp` heic brand, EBML file with HLS text).
**Test procedure**: one job per file; log which binary ran and with which environment.
**Expected behavior**: JPEG/PNG/WebP/GIF and HEIC/AVIF brands -> the image path, all with the one environment (`VIPS_BLOCK_UNTRUSTED=1`); video containers -> poster path; anything else `Unsupported`; SVG/PDF/Magick loaders absent (`vips -l` list has none).
**Pass criteria**: the sniff table (7 inputs) matches the expected path for each.
**Fail criteria**: a mismatched path, a still run without `VIPS_BLOCK_UNTRUSTED=1`, or an SVG/PDF load.
**Implemented (AZ-3866)**: `st_sniffing.rs`, one `render_still` job per input on the `test-stubs` variant (interactive decoder); the path is read from the stub log, and every call of a job must belong to it (image path: vips calls only; poster path: `ffprobe` and `ffmpeg` first, then only the image step of the frame `ffmpeg` made; refused: no call; any mix, shell or other tool fails the case). The seven inputs and the measured outcome (2026-11-28): JPEG with an HTML tail, image path, renders; `GIF89a` over HTML, image path, `Corrupt`; an MP4 whose `ftyp` brand is `heic`, image path, `Corrupt` (asserted: no `ffmpeg` or `ffprobe` call); an EBML header over an HLS playlist naming `/etc/passwd`, poster path, `Corrupt` from `ffprobe`; the controls: a JPEG (image path, renders), an MP4 (poster path, renders) and an SVG (no call, `Unsupported`). Every vips call ran with exactly `VIPS_BLOCK_UNTRUSTED=1` and `VIPS_CONCURRENCY=2`, every ffmpeg and ffprobe call with an empty environment, and no answer restarted the runner. `vips -l` of the release image lists 31 loaders and none of `svgload`, `pdfload`, `popplerload`, `pdfiumload`, `magickload`.

### ST-10-4: Information disclosure in logs and errors
**Summary**: logs and errors carry no user paths or large stderr.
**Traces to**: AC-25
**Attack vector**: log injection and leakage via decoder stderr.
**Test procedure**: force a kill with a stub writing 1 MiB of stderr containing a fake secret and ANSI/newline sequences.
**Expected behavior**: log holds at most a 2 KiB sanitised tail, no control characters, no job directory paths of user content (`job_id` only).
**Pass criteria**: tail length <= 2,048 and sanitised.
**Fail criteria**: unsanitised or longer.
**Implemented (AZ-3866)**: `st_logs.rs` on the `test-stubs` variant: a stub writes 1 MiB of stderr (a fake secret, ANSI colour codes, `\r` and `\n`) and hangs until the 2 s wall kills it. The one `media tool failed` line is JSON whose tail is printable ASCII with every control character replaced by `?` (`?[31mred?[0m`), at most 2,048 bytes; the whole runner log stays under 16 KiB and holds no `/scratch` path, no `job_dir` and no host path of the job or the scratch volume; the bare job id is allowed (description section 8 wants it in every job line). Measured 2026-11-28: tail 422 bytes (the log layer shortens the error text further), whole log 2,180 bytes (2,276 bytes once the lines carry `job_id`, AZ-4402). **Job id (AZ-4402, G-10-10 resolved)**: case `st_10_4_every_line_of_a_job_names_the_job_by_its_id_and_no_other_line_names_one` runs the killed noisy job and then a job that succeeds, both in directories named by a UUID (as 09 names them): the lines of each job form one unbroken run whose every line carries that `job_id` (the killed job: `media tool failed`, `job finished`; the good job: `job finished`), and every other line (start-up, `connection accepted`, `connection closed`, the hostile-class outcome written after the reply) carries none. Measured 2026-11-28 on the images of the current tree: 2 and 1 job lines, 12 other lines without an id; the same case fails on the images of batch 143 (no `job_id`).

## Acceptance Tests

### AT-10-1: Corpus run, then normal service
**Summary**: component acceptance for hostile input.
**Traces to**: AC-25
**Preconditions**:
- Both decoders running; DS-16 and DS-03 available.

**Steps**:

| Step | Action | Expected Result |
|------|--------|-----------------|
| 1 | Send every DS-16 item as a job | typed failure each time, no data exposure |
| 2 | Send the control image and control video | both succeed |
| 3 | Inspect containers | no extra processes, scratch empty, containers healthy |

**Implemented by** the IT-10-20 corpus case `it_corpus.rs` `it_10_20_every_red_team_item_ends_in_a_typed_failure_with_nothing_exposed_and_the_controls_pass` (AZ-3865), which runs these three steps on both decoders: every DS-16 item as `probe`, `render_still` and a CPU `transcode` (typed failures, no `/etc/passwd` line and no environment entry in any output or log), then the control image and video, then the group-end check (`Decoder::finish`: one runner and its init only, `work/` and the scratch volume empty, the container running). "Healthy" is read as running and answering `hello` after every job; Docker's own healthcheck status is not asserted, because it is informational (description section 8) and restarts to `starting` after each hostile-class restart. The zip-bomb metadata items are not DS-16 items: by decision D10 (2026-11-29, option A) they end in a typed, bounded answer rather than a failure (IT-10-20 expected result), asserted by the gated cases `it_metadata_bombs.rs` `it_10_20_metadata_bomb_*`. DS-16 is made by the harness by the `test-data.md` recipe: `NOT-RUN(DATA)` for the `gen_redteam.py` files until E-31/c21 ships them.

### AT-10-2: Correct outputs and kill timing
**Summary**: orientation, remux and stall behaviour as acceptance.
**Traces to**: AC-11, AC-45
**Preconditions**:
- DS-08 clips, DS-35.

**Steps**:

| Step | Action | Expected Result |
|------|--------|-----------------|
| 1 | Transcode rotated and VFR clips | orientation correct, drift <= 40 ms |
| 2 | Remux the moov-at-end clip | packets identical, index first |
| 3 | Stop ffmpeg mid-transcode | `Stalled` within 90 s of the last progress line; CPU rerun is 09's (sys FT-N-06) |

**Implemented by** three cases of `it_transcode.rs` (AZ-3865) on the release general decoder: step 1 `it_10_9_rotated_clips_come_out_upright_and_a_variable_rate_clip_keeps_its_beeps_in_place` (90/180/270 rotated clips upright, beep onsets within 40 ms), step 2 `it_10_11_a_remux_copies_the_packets_and_moves_the_index_first` (packet MD5s equal, `moov` first), step 3 `it_10_13b_with_the_default_90_s_stall_kill_a_stopped_ffmpeg_is_stalled_90_s_after_its_last_progress` (90 s to 92 s after the last progress line). They run on clips the harness makes; DS-08 and DS-35 are `NOT-RUN(DATA)` until E-31/c21 ships them.

## Test Data Management

**Required test data**:

| Data Set | Description | Source | Size |
|----------|-------------|--------|------|
| DS-03 | 100 JPEG, 20 HEIC, orientations | `gen_photos.py` plus generated orientations 2, 4, 5, 7 | about 450 MB |
| DS-05 base, DS-06 base | 30 s base clips (1080p SDR, 4K HLG) | `gen_video.py` before looping; the base files are kept as artifacts with the manifest entries of description section 13.5 (G-10-3, requirement on E-31/c21) | about 70 MB, 150 MB (DS-06 3 GB / 20 loops) |
| DS-07, DS-35 | compliant, edge, control clips | `gen_video.py` | about 300 MB |
| DS-08 subset | rotated, VFR, flash-frame and beep clips | `gen_video.py mixed` | about 800 MB |
| DS-16 | red-team media | `gen_redteam.py` | 20 GB apparent, 30 MB allocated |
| stub markers | small files selecting stub behaviour | written with the tests | < 1 MB |

**Setup procedure**:
1. Build or pull the decoder image (and the `test-stubs` variant) by digest; start the container with production flags (`read_only`, `cap_drop ALL`, `no-new-privileges`, seccomp, `network_mode: none`, `init: true`, `restart: unless-stopped`).
2. The harness creates `/scratch/<job id>/in/source` with mode 0440 and group `decoder_gid`, then sends the request; reference outputs (SSIM, packet hashes) come from the harness's own libvips/ffprobe, never from the runner's report.

**Teardown procedure**:
1. Remove job trees, restart the container if hostile-class, check the scratch volume is empty and no stray process remains.

**Data isolation strategy**: a unique job directory per test on a per-test scratch volume (tmpfs for the interactive decoder, disk for the general one); the container is recreated between groups that end hostile-class; tests share no files. Real vips and ffmpeg run everywhere; the only substitutes are the stub binaries of the `test-stubs` variant, used solely to create hostile behaviour that real tools do not produce on demand.

## Spec gaps found

- G-10-1: RESOLVED 2026-11-11 (AZ-3850, agent decision, owner may overturn): `test-stubs` Dockerfile target with one compiled stub binary, no runtime config key; description section 13.4. E-19/c15 builds it.
- G-10-2: whether a descendant that the kill-all walk finds alive (and kills) counts as a hostile-class outcome is ambiguous ("a descendant found alive at this point").
- G-10-3: DS-05/06 are generated as 10-minute loops; tests need the 30 s base files exposed in the manifest. Requirement recorded (AZ-3850, description section 13.5); stays open until E-31/c21 ships the files.
- G-10-4: RESOLVED 2026-11-11 (AZ-3851, agent decision, owner may overturn): feature `test-freeze` with a `SIGUSR1` handler that blocks only the main loop; description section 3 and 13.6; E-19/c07b implements, E-19/c15 and IT-10-18 use it.
- G-10-5: SVG named `.png`: step 1 of the image profile says `Unsupported` for unsniffable input, while the same paragraph says it fails as `Corrupt`; tests accept either typed code.
- G-10-6 (resolved 2026-11-11 by the owner: SSIM >= 0.95 against the harness render of an equivalent chain; formerly record-only): poster-frame HDR tolerance was an open owner item; measured SSIM values are recorded (AZ-3851, description section 13.3), the tolerance is still the owner's. Reference decided 2026-11-11 (owner): the harness render of an equivalent chain; tolerance still to be confirmed (recommended 0.95, as AC-10).
- G-10-7: the reply type for a peer protocol violation is not in the `DecodeError` list (tests accept a typed error or a closed socket, then require the exit).
- G-10-8 (closed 2026-11-29, D10 A: bounded render accepted; found 2026-11-28 by AZ-3865): IT-10-20 lists "zip-bomb metadata" among the items that must end in a typed `DecodeError`, but a valid picture whose `zTXt` chunk is a decompression bomb renders: libpng (the image's PNG loader) stops inflating the chunk, memory stays bounded and the output carries no metadata. Either the expected result accepts such a render (bomb dropped, output without metadata, runner memory bounded), or the runner must refuse a picture with an oversized metadata chunk (a product change). Decided (owner, D10 option A): the expected result of IT-10-20 accepts the bounded result (a render without metadata or a typed `LimitExceeded`, memory within the container, the decoder answering `hello` afterwards), the decoder is unchanged, the variants below are gated cases (`it_metadata_bombs.rs` `it_10_20_metadata_bomb_*`), and their recipe stands next to DS-16 in `test-data.md`.
  - Library facts (read 2026-11-28 in the cached `build-media` stage of `deploy/docker/decoder.Dockerfile`; the release image has no `-dev` headers): libpng 1.6.48-1+deb13u6 (Debian trixie, the same package in the release image), `pnglibconf.h` `PNG_USER_CHUNK_MALLOC_MAX 8000000` and `PNG_USER_CHUNK_CACHE_MAX 1000`; libvips 8.18.7 `libvips/foreign/vipspng.c` `read_new()` calls `png_set_chunk_malloc_max(read->pPng, 50 * 1024 * 1024)` and `png_set_chunk_cache_max(read->pPng, 100)` (`HAVE_PNG_SET_CHUNK_MALLOC_MAX` is set in its `config.h`) and copies at most `MAX_PNG_TEXT_CHUNKS` = 50 text chunks into the image metadata (`pforeign.h`). So one chunk inflates to at most 50 MiB, about 100 ancillary chunks are read, and libpng keeps the text of each up to its first NUL. libheif 1.23.7 is built with `WITH_HEADER_COMPRESSION=OFF` and `WITH_UNCOMPRESSED_CODEC=OFF` and links no `libz`: a `deflate` or `compress_zlib` metadata item is answered `Unsupported_header_compression_method` without inflating (`libheif/file.cc`), so no HEIC variant was built.
  - Measured on the release image with production flags, both decoders, `probe` and `render_still` each (`it_metadata_bombs.rs`, batch 142 cases `measure_g_10_8_*`, now the gated cases `it_10_20_metadata_bomb_*` except the 99 zero-filled chunks; developer host, load average 8 to 88, times informational; `memory.peak` counts from the container's start, so each `render_still` value also holds the `probe` before it on the same container): one `zTXt` of 1 GiB of zeros, one compressed `iTXt` of 1 GiB of letters, and an `iCCP` whose header claims 1 GiB all render 64x64 in about 1 s with a container `memory.peak` of 5 to 10 MiB and no restart (the inflate stops at the 50 MiB limit and the chunk is dropped). An `iCCP` of 50 MiB minus 64 KiB whose header agrees renders in 1.5 s at 304 MiB. 1000 `zTXt` of 4 MiB of letters each (3.9 GiB in all; only about 100 are read) render in 18 s with a peak of 1800 MiB on both decoders, no restart (the interactive container's limit is 2048 MiB). 99 `zTXt` of 50 MiB minus 64 KiB of letters each (4.8 GiB) end `LimitExceeded{memory}` in 11 to 13 s with a restart: on the general decoder the guard kills at its 2 GiB photo limit (peak 2055 MiB, no OOM kill); on the interactive decoder the container's limit is reached first and the kernel OOM-kills the `vips` child (peak 2048 MiB, `oom_kill` 1), which the runner answers as `LimitExceeded{memory}`. The same 99 chunks of zeros keep the memory at 109 to 214 MiB and take the time instead. First measured at `probe` 102 s and `render_still` `LimitExceeded{wall}` after 218 s, because each of the job's three children (two `vipsheader` calls, then `vips thumbnail`) got the whole 120 s photo wall; since the runner bounds the whole job by the wall (each child gets the time left, batch 142 review; `tests/image_hostile.rs` `three_children_that_each_fit_the_wall_cannot_add_up_past_it`): `probe` 96.8 s, `render_still` `LimitExceeded{wall}` after 120.01 s with a restart (exit 3), peak 119 MiB. No variant ended without a typed answer.
- G-10-10: RESOLVED 2026-11-28 (AZ-4402, option A of AZ-3866): description section 8 and ST-10-4 ("`job_id` only") want the runner's log lines to name the job by its `job_id`; the shared field set had none. `sc_observability` now has an optional `job_id` field (a UUID; any other value is dropped and counted) and `job_span(Uuid)`. The request carries no job id, only `job_dir`; the runner takes the id from its last component, which 09 names after the worker job's UUID (`<scratch root>/<job id>`, `worker/src/scratch/mod.rs`), and a name that is not a UUID gives no id. The runner enters the span on the connection thread from the job request until its reply (or, when no reply goes out, until the job thread is joined) and on the job thread for the whole job; nothing else in a line changes. Case `st_10_4_every_line_of_a_job_names_the_job_by_its_id_and_no_other_line_names_one` (ST-10-4) is in the gate.
- G-10-9 (open for the CPU count only, E-31 owner, found 2026-11-28 by AZ-3865): the decoder services of `tests/compose.test.yml` and `deploy/compose/compose.dev.yml` carry the seccomp profile and the isolation flags, (the restart policy was added by AZ-4427, batch 155) and `decoder-general` gets `${WORKER_CPUS:-2}` CPUs where this file and `environment.md` say 4 (finding F6 of batch 109). The harness starts its containers with `unless-stopped` and 4 CPUs.
