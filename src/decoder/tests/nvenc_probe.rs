//! AZ-3862 through the real runner binary and the host's real ffmpeg: with `nvenc = off` no test
//! encode runs and `hello` reports no GPU; with `nvenc = on` exactly one test encode runs at start
//! and `hello` reports what the host's own encoder does with the same arguments. No tool is
//! scripted to succeed: the reference is the host ffmpeg run by the test itself.
//!
//! On a host without a usable `h264_nvenc` (CI) the probe fails and a `Plan` for `Nvenc` answers
//! `EncoderFailed` without running a child or crashing, so the supervisor reruns it on the CPU
//! (AC-1, AC-2, AC-28). On a host with an NVIDIA GPU the probe passes and the
//! same case encodes a 1080p clip on the GPU and forces a real encoder failure (AC-3, informational:
//! REF-NV is the GPU inside the decoder container, NOT-RUN where that is absent).
mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use common::hello;
use common::media::{
    Media, MediaRunner, path_with_scripts, real_tool, recorded_calls, recording_script, transcode,
    video_limits,
};
use common::reference::record;
use common::video_measure::bitrate_windows;
use common::video_ref::Clips;
use media_shared::decoder_protocol::{Capabilities, DecodeError, Response, TranscodeResult};
use media_shared::policy::{AudioPlan, Encoder, Plan};
use tempfile::TempDir;

/// The test encode as 10 section 4 and the version-1 `Params` table give it (written out here so
/// that the expectation does not come from the runner's code).
const PROBE_ARGS: [&str; 29] = [
    "-nostdin",
    "-hide_banner",
    "-loglevel",
    "error",
    "-filter_complex",
    "nullsrc=s=256x256:d=0.1",
    "-c:v",
    "h264_nvenc",
    "-preset",
    "p5",
    "-tune",
    "hq",
    "-rc",
    "vbr",
    "-cq",
    "23",
    "-b:v",
    "0",
    "-profile:v",
    "high",
    "-pix_fmt",
    "yuv420p",
    "-maxrate",
    "7M",
    "-bufsize",
    "2M",
    "-f",
    "null",
    "-",
];
const HOST_PROBE_LIMIT: Duration = Duration::from_secs(30);
const COMPLIANT_BITRATE: u64 = 10_000_000;

fn plan(encoder: Encoder) -> Plan {
    Plan::Transcode {
        params_version: 1,
        encoder,
        scale_to_short_edge: 1080,
        tone_map: false,
        audio: AudioPlan::Aac,
        faststart: true,
    }
}

/// Whether the host's own ffmpeg completes the test encode: the independent reference.
fn host_encoder_works() -> bool {
    let mut child = Command::new(real_tool("ffmpeg"))
        .args(PROBE_ARGS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("run the host ffmpeg");
    let deadline = Instant::now() + HOST_PROBE_LIMIT;
    loop {
        if let Some(status) = child.try_wait().expect("wait for the host ffmpeg") {
            return status.success();
        }
        if Instant::now() >= deadline {
            child.kill().expect("kill the host ffmpeg");
            child.wait().expect("reap the host ffmpeg");
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// A runner whose `ffmpeg` records every call before it runs the real one.
fn recorded_runner(nvenc: &str) -> (MediaRunner, TempDir, std::path::PathBuf, TempDir) {
    let logs = TempDir::new().expect("log dir");
    let log = logs.path().join("ffmpeg.calls");
    let (bin, path) = path_with_scripts(&[("ffmpeg", &recording_script("ffmpeg", &log))]);
    let runner = MediaRunner::start_with(&[("SUNNYCLOUD_NVENC", nvenc)], &path);
    (runner, bin, log, logs)
}

fn calls(log: &Path) -> Vec<Vec<String>> {
    if log.exists() {
        recorded_calls(log)
    } else {
        Vec::new()
    }
}

fn args_of(call: &[String]) -> Vec<&str> {
    call.iter()
        .filter_map(|line| line.strip_prefix("arg "))
        .collect()
}

fn capabilities(runner: &MediaRunner) -> Capabilities {
    let mut client = runner.connect();
    client.send(hello());
    match client.expect_response(Duration::from_secs(5)) {
        Response::Capabilities(capabilities) => capabilities,
        other => panic!("hello answered {other:?}"),
    }
}

fn transcoded(response: Response, what: &str) -> TranscodeResult {
    match response {
        Response::TranscodeResult(result) => result,
        other => panic!("{what}: {other:?}"),
    }
}

#[test]
fn nvenc_off_runs_no_test_encode_and_hello_reports_no_gpu() {
    // Arrange
    let (runner, _bin, log, _logs) = recorded_runner("off");

    // Act
    let capabilities = capabilities(&runner);

    // Assert
    assert_eq!(
        (capabilities.nvenc_probe_ok, capabilities.nvenc_sessions),
        (false, 0)
    );
    assert!(calls(&log).is_empty(), "ffmpeg ran: {:?}", calls(&log));
    assert!(!runner.log().contains("nvenc probe"), "{}", runner.log());
}

#[test]
fn nvenc_on_runs_one_test_encode_and_hello_reports_what_the_host_encoder_does() {
    // Arrange
    let expected = host_encoder_works();
    let media = Media::new();
    let clips = Clips::new();
    let (mut runner, _bin, log, _logs) = recorded_runner("on");

    // Act
    let capabilities = capabilities(&runner);

    // Assert
    let at_start = calls(&log);
    assert_eq!(at_start.len(), 1, "one test encode at start: {at_start:?}");
    assert_eq!(args_of(&at_start[0]), PROBE_ARGS);
    assert_eq!(
        (capabilities.nvenc_probe_ok, capabilities.nvenc_sessions),
        (expected, u32::from(expected))
    );
    let mut client = runner.connect();
    if expected {
        let clip = clips.phone_1080p(4, 19_000);
        let job = runner.job(&fs::read(&clip).expect("clip"));
        let (answer, _) = transcode(&mut client, &job, plan(Encoder::Nvenc), video_limits());
        let result = transcoded(answer, "the GPU encode of a 1080p clip");
        let video = result.probe_of_output.video.as_ref().expect("video");
        let (worst, average) = bitrate_windows(&job.join("out/result.mp4"));
        assert_eq!(
            (
                video.codec.as_deref(),
                video.profile.as_deref(),
                video.width,
                video.height
            ),
            (Some("h264"), Some("High"), 1920, 1080)
        );
        assert_eq!(video.pix_fmt.as_deref(), Some("yuv420p"));
        assert!(
            video.bitrate.is_some_and(|rate| rate <= COMPLIANT_BITRATE),
            "{video:?}"
        );
        assert!(worst <= COMPLIANT_BITRATE, "worst 1 s window {worst} bit");
        let tiny = runner.job(&media.sized_mp4(32, 32));
        let (failed, _) = transcode(&mut client, &tiny, plan(Encoder::Nvenc), video_limits());
        assert!(
            matches!(failed, Response::Error(DecodeError::EncoderFailed { exit_code }) if (1..=255).contains(&exit_code)),
            "a frame below the NVENC minimum: {failed:?}"
        );
        let (rerun, _) = transcode(&mut client, &tiny, plan(Encoder::Cpu), video_limits());
        transcoded(rerun, "the CPU rerun of the same job");
        record(
            "AZ-3862 host GPU",
            &format!(
                "probe passed; 1080p GPU encode bitrate {:?}, worst 1 s window {worst} bit, average {average:.0} bit/s; 32x32 GPU encode {failed:?}; CPU rerun ok",
                video.bitrate
            ),
        );
    } else {
        let job = runner.job(&media.av_mp4(true));
        let (refused, _) = transcode(&mut client, &job, plan(Encoder::Nvenc), video_limits());
        assert_eq!(
            refused,
            Response::Error(DecodeError::EncoderFailed { exit_code: 1 }),
            "an unproven GPU plan falls back to the CPU through EncoderFailed (AC-28)"
        );
        assert!(
            runner
                .log()
                .contains("GPU plan refused: the NVENC probe did not pass"),
            "{}",
            runner.log()
        );
        let (cpu, _) = transcode(&mut client, &job, plan(Encoder::Cpu), video_limits());
        transcoded(cpu, "the CPU encode after the refused GPU plan");
        record(
            "AZ-3862 host GPU",
            "NOT-RUN(H-GPU): the host ffmpeg cannot run h264_nvenc; probe false, Nvenc plan EncoderFailed, CPU plan ok",
        );
    }
    let jobs = calls(&log)[1..].to_vec();
    assert!(
        !expected
            || jobs
                .iter()
                .any(|call| args_of(call).contains(&"h264_nvenc")),
        "a passed probe lets the GPU plan use h264_nvenc"
    );
    assert!(
        expected
            || jobs
                .iter()
                .all(|call| !args_of(call).contains(&"h264_nvenc")),
        "without a passed probe no job runs h264_nvenc: {jobs:?}"
    );
    assert!(runner.log().contains("nvenc probe"), "{}", runner.log());
}
