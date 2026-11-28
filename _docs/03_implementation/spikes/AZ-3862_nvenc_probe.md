# Spike record AZ-3862: NVENC probe by test encode [v1.1]

**Ticket**: AZ-3862 (E-19/c13), component 10_decoder
**Run**: 2026-11-28, batch 141
**Host**: developer workstation, AMD Ryzen 9 3900XT, NVIDIA GeForce RTX 3080, driver 595.99.02, Docker 29.1.3; host ffmpeg 8.0.1 (Ubuntu build, `h264_nvenc` compiled in). Not REF-NV. The host was loaded by other projects' builds during the run, so the timings are INFORMATIONAL.

## What was built

- `nvenc` config key read by the runner: `off` (default) or `on`; any other value refuses the start (`src/decoder/src/config.rs`).
- Start-up probe (`src/decoder/src/nvenc.rs`): with `nvenc = on`, one real test encode before the socket is bound, under the process guard (cleared environment, own process group, rlimits, 20 s wall), result cached for the life of the runner. A probe-only deadline of 30 s (review finding, 2026-11-28): a child stuck in the GPU driver in uninterruptible sleep ignores the guard's SIGKILL and its reap would block for good, before the self-abort watchdog exists (its 20 s default is also shorter than the probe's worst case); the deadline thread logs it and exits the runner with code 4, so Compose restarts the container instead of leaving one that never binds its socket. A repeatable driver hang then shows as a restart loop with that log line; the operator turns `nvenc` off.
- A refused `Nvenc` plan (probe not passed) logs one warning, so its `EncoderFailed{exit_code: 1}` is told apart from an encoder that exited 1. Argv: `-nostdin -hide_banner -loglevel error -filter_complex nullsrc=s=256x256:d=0.1` plus exactly the job's NVENC options, then `-f null -` (`src/decoder/src/video_args/encoder.rs`). The image has no `lavfi` device (`--disable-devices`), so the source is the `nullsrc` filter, which the image has. With `nvenc = off` nothing runs.
- `hello`: `nvenc_probe_ok` and `nvenc_sessions` come from the cached probe (`src/decoder/src/build_facts.rs`).
- `Plan::Transcode{encoder: Nvenc}`: the same CPU filter chain (scale, tone map, BT.709 tags) and `-c:v h264_nvenc -preset p5 -tune hq -rc vbr -cq 23 -b:v 0 -profile:v high -pix_fmt yuv420p -maxrate 7M -bufsize 2M`; no CUDA filter, no hardware frames. The values are in the `Params` table of version 1 (`src/decoder/src/params.rs`).
- A non-zero exit of the GPU encode is `EncoderFailed{exit_code}` through the existing encoder check; the supervisor reruns on the CPU (AZ-3877, already done).

## GPU reachability from a container on this host

| Check | Result |
|---|---|
| `nvidia-ctk`, `nvidia-container-cli` | not installed |
| `docker info` runtimes | `io.containerd.runc.v2 runc` (no `nvidia`) |
| CDI spec directories `/etc/cdi`, `/var/run/cdi` | do not exist |
| `docker run --gpus all ...` | `could not select device driver "" with capabilities: [[gpu]]` |
| `docker run --device nvidia.com/gpu=all ...` | `CDI device injection failed: unresolvable CDI devices nvidia.com/gpu=all` |
| `/dev/nvidia0`, `/dev/nvidiactl`, `/dev/nvidia-uvm` on the host | present, mode 0666 |

No container can reach the GPU through the documented path (REF-NV: driver plus `nvidia-container-toolkit`). Hand-mounting the device nodes and the driver libraries would bypass that path and was not done. In addition, the shipped image's ffmpeg 9.1 has no `h264_nvenc` (`ffmpeg -encoders` in the image lists none): decision D4.

## Results

| AC | Where | Result |
|---|---|---|
| AC-1 off by default | unit (`config.rs`, `nvenc.rs`), host process (`tests/nvenc_probe.rs`: no ffmpeg call recorded, `hello` false/0, no probe line in the log), container (`it_nvenc.rs`: release image, `hello` false/0, no probe line) | PASS |
| AC-2 on, no GPU | container (`it_nvenc.rs`): release image with `SUNNYCLOUD_NVENC=on`: the probe runs and fails (exit 8, `Unrecognized option 'rc'`: the image's ffmpeg has no `h264_nvenc`, so its private options are unknown), `hello` false/0, an `Nvenc` plan answers `EncoderFailed{exit_code: 1}` before any child runs, the runner is not restarted, the CPU plan of the same job succeeds; on the `test-stubs` image the refused plan starts no child and no job argv names `h264_nvenc` | PASS (container suite on `sunnycloud-decoder:w141` and `w141-test`: 54 of 54 cases passed, the three `it_10_20_*nvenc*` cases among them) |
| AC-3 on REF-NV (GPU inside the decoder container) | | `NOT-RUN(H-GPU)`: no `nvidia-container-toolkit` on this host (table above) and no `h264_nvenc` in the image (D4) |
| AC-3, informational, host process | `tests/nvenc_probe.rs` with the real runner binary and the host ffmpeg on the RTX 3080: the probe passed, `hello` true/1; a 4 s 1080p 19 Mbit/s SYNTHETIC clip encoded on the GPU passes the runner's output check (H.264 High, `yuv420p`, 1920x1080) at 8.04 Mbit/s, worst 1 s window 8.63 Mbit; a 32x32 clip (below the NVENC minimum frame size) answers `EncoderFailed{exit_code: 234}`, and the CPU rerun of that job succeeds | PASS on this host; not a REF-NV result |

The host test is the same on every host: it runs the probe argv with the host's own ffmpeg first and expects `hello` to say the same. On a host without a usable `h264_nvenc` (CI) it checks the refusal branch instead and records `NOT-RUN(H-GPU)`.

## Speed (INFORMATIONAL, host ffmpeg, not the container)

40 s 1080p SYNTHETIC clip (testsrc2 with noise, 19 Mbit/s H.264), host ffmpeg 8.0.1 with the runner's argv (first video and audio, scale, BT.709 tags, AAC), `taskset -c 0-3`, two runs each, host load average about 40 at the time:

| Encoder options | Wall (two runs) | s per s of media | Output video |
|---|---|---|---|
| CPU: `libx264 -preset veryfast -crf 23 ... -maxrate 8M -bufsize 2M -threads 4` | 20.00 s, 19.86 s | 0.50 | High, `yuv420p`, 7.8 Mbit/s |
| GPU, as built (D3 option C): `h264_nvenc ... -maxrate 7M -bufsize 2M` | 5.80 s, 5.87 s | 0.15 | High, `yuv420p`, 7.0 Mbit/s |
| GPU, the spec flags only (D3 option A) | 5.57 s, 5.82 s | 0.14 | High, `yuv420p`, 15.6 Mbit/s (not compliant) |

The GPU path is about 3.4 times the CPU path on this host (NFT-PERF-18 asks 1.3 times on REF-NV); decoding and scaling stay on the CPU, so tone-mapped HDR will gain less (risk 3, gate S10).

## Decision cards

### D1: what `nvenc_sessions` reports

**Question.** The spec says "nvenc_sessions equals the probed limit", but one test encode proves one session; the GPU's own limit (12 on GeForce, by NVIDIA's driver policy) can only be found by holding many sessions open at once.

| Option | Evidence | Cost | Undo |
|---|---|---|---|
| A (applied): 1 when the probe passed, 0 otherwise | the probe opens one session; the runner runs one job at a time (a second job request is `Busy`, `src/decoder/src/connection.rs:125`), so it never holds more than one | the supervisor cannot learn how many decoders could share one GPU | one constant in `nvenc.rs` |
| B: probe N concurrent sessions at start (one ffmpeg with N null outputs, bisected up to a cap) | not measured | 2 to 5 s more start time; the probe takes up to N GPU sessions, so it can make another decoder's running encode fail; the number is shared by every decoder on that GPU | replace the probe |
| C: a fixed table by GPU class | none (no encode proves it) | a promise the runner did not check | remove the table |

**Recommendation**: A. It reports only what the runner proved, and nothing in the supervisor reads the number today (`src/worker/src/policy_step/mod.rs:43-44` uses `nvenc_probe_ok` only).

### D2: an `Nvenc` plan on a runner whose probe did not pass

**Settled by `_docs/00_problem/acceptance_criteria.md:32`, applied** (coordinator, 2026-11-28): AC-28 says "If the GPU is missing or a job fails, the job falls back to CPU", and the task's AC-2 allows `EncoderFailed`. The runner answers `EncoderFailed{exit_code: 1}` (`src/decoder/src/video.rs` `gpu_gate`, constant `UNPROVEN_GPU_EXIT_CODE`; no encoder ran, and the protocol range of the field is 1 to 255) before any child runs; the answer is not hostile-class, so the runner keeps serving.

Supervisor side, read only: `EncoderFailed` with any exit code is rerunnable (`src/worker/src/slot_loop/failure.rs:130-134`); `grant_rerun` spends the claim's one rerun and `transcode` replaces the plan with `cpu_transcode_plan(input)` (`src/worker/src/slot_loop/job.rs:185-190`), so the job reruns on the CPU with no change in the worker (`src/worker/tests/slot_loop_nvenc.rs`, `failed_nvenc_encode_is_rerun_once_on_the_cpu_and_the_job_succeeds`, already covers it). Limit: the rerun is the claim's only one (shared with a probe rerun, `job.rs:113`); a second `EncoderFailed` or `Stalled` in the same claim ends the job permanent.

Options that were on the card: A `Unsupported` (the answer before this task: the supervisor ends the job permanent, `failure.rs:153`, against AC-28); B `EncoderFailed` (applied); C `ProtocolViolation` (a restart for a planning mistake).

### D3: the rate cap of the GPU encode

**Question.** The spec gives exact flags (`-cq 23 -b:v 0`, no `maxrate`), and AC-3 asks that the output pass the same validation as the CPU path (compliance: at most 10 Mbit/s). They do not agree.

| Option | Measured (host RTX 3080, SYNTHETIC noisy 1080p at 19 Mbit/s) | Cost | Undo |
|---|---|---|---|
| A: the spec flags only | 6 s clip: 15.9 Mbit/s | the output fails the supervisor's compliance check: `OutputInvalid`, permanent, no CPU rerun | |
| B: the CPU path's `-maxrate 8M -bufsize 2M` | 10 s clip: 8.30 Mbit/s, worst 1 s window 9.95 Mbit; 4 s clip through the runner: 9.43 Mbit/s, worst window 10.02 Mbit | at the bound: a short clip crosses the 1 s window rule IT-10-8 asserts for the CPU path | `Params` values |
| C (applied): `-maxrate 7M -bufsize 2M` | 10 s: 7.20 Mbit/s, worst 8.76; 6 s: 7.27, worst 8.63; 4 s through the runner: 8.04, worst 8.63 | about 1 Mbit/s less for the GPU path than B | `Params` values (a new `params_version` once released) |

**Recommendation**: C. It is the only measured option that keeps both the average and the worst 1 s window under 10 Mbit/s. Applied against the letter of the spec's flag list, because the spec's own AC-3 fails without a cap; the owner confirms or picks another cap.

### D4: `h264_nvenc` in the image

**Question.** The image recipe (`deploy/docker/ffmpeg.configure`: `--disable-autodetect`, no NVENC) builds an ffmpeg without `h264_nvenc`, so the probe fails on every host and v1.1 cannot use a GPU.

| Option | What | Cost | Undo |
|---|---|---|---|
| A (today, kept): no NVENC in the image | probe always false, CPU path only | AC-28 cannot pass on REF-NV | n/a |
| B: NVENC in every image | `ffmpeg.configure` gains `--enable-ffnvcodec` and `--enable-nvenc`; `decoder.Dockerfile` build-media gains the `libffmpeg-nvenc-dev` headers (nv-codec-headers, MIT, from Debian); no runtime library in the image (the driver's `libcuda.so.1` and `libnvidia-encode.so.1` come from the host through the container toolkit) | the media layers rebuild (about 25 minutes); ffmpeg gains the NVENC wrapper code, used only with `nvenc = on` | revert the two lines |
| C: a separate GPU image variant | B in a second target | a second image to build, scan and release | drop the target |

**Recommendation**: B, as part of the v1.1 image (the spec's flagged concern names E-19/c14a). Not applied: `ffmpeg.configure` is outside this task's paths and the change alters the shipped image. The licence stays GPL (nv-codec-headers is MIT; no `--enable-nonfree`, no CUDA SDK, no NPP).

## Needed outside this task's paths

- `deploy/docker/ffmpeg.configure` (D4): add `--enable-ffnvcodec` and `--enable-nvenc` under the codec lines. Together with `libffmpeg-nvenc-dev` in the `build-media` apt list of `deploy/docker/decoder.Dockerfile` (mine, not changed until D4 is decided).
- `src/shared/config/src/table.rs:256`: `nvenc: Text = dflt("off", WR)` could carry `.one_of(&["on", "off"])` so the loader refuses other values for both readers; today the worker (`src/worker/src/settings.rs:22`) and the runner (`src/decoder/src/config.rs`) each check it.
- REF-NV run (FT-P-28, NFT-PERF-18): a host with `nvidia-container-toolkit`, the decoder container started with `--gpus 'all,"capabilities=compute,video,utility"'` (the `video` capability mounts `libnvidia-encode.so.1`), `SUNNYCLOUD_NVENC=on`, an image built with D4.
