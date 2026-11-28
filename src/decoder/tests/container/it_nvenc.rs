//! IT-10-20, NVENC part (AZ-3862 AC-1, AC-2) on the decoder image as shipped: no container of the
//! suite gets a GPU, and the image's ffmpeg is built without `h264_nvenc`, so `nvenc = on` runs the
//! start-up test encode and it fails. `hello` then reports no GPU, a `Plan` for `Nvenc` answers
//! `EncoderFailed` without a child, a crash or a restart (the supervisor reruns it on the CPU), the
//! CPU plan of the same job runs, and no job's argv names `h264_nvenc`. The GPU path (AC-3, FT-P-28) needs REF-NV: a GPU inside this container.

use std::time::Duration;

use media_shared::decoder_protocol::{DecodeError, Request, Response};
use media_shared::policy::{AudioPlan, Encoder, Plan};

use crate::common::media::Media;
use crate::decoder::{Decoder, Flavor, Job, release_image, stub_image};
use crate::peer::{Peer, video_limits};
use crate::refs::record;

const WAIT: Duration = Duration::from_secs(120);
const NVENC_ON: [(&str, &str); 1] = [("SUNNYCLOUD_NVENC", "on")];
/// What an `Nvenc` plan gets from a runner whose probe did not pass: the supervisor reruns it on
/// the CPU (AC-28, `acceptance_criteria.md:32`).
const ENCODER_FAILED: Response = Response::Error(DecodeError::EncoderFailed { exit_code: 1 });

fn transcode(peer: &mut Peer, job: &Job, encoder: Encoder) -> Response {
    let plan = Plan::Transcode {
        params_version: 1,
        encoder,
        scale_to_short_edge: 1080,
        tone_map: false,
        audio: AudioPlan::Aac,
        faststart: true,
    };
    peer.call(
        Request::Transcode {
            job_dir: job.dir(),
            plan,
            limits: video_limits(),
        },
        WAIT,
    )
}

fn names_nvenc(line: &serde_json::Value) -> bool {
    line["argv"]
        .as_array()
        .is_some_and(|argv| argv.iter().any(|arg| arg == "h264_nvenc"))
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_nvenc_off_runs_no_test_encode_and_hello_reports_no_gpu() {
    // Arrange
    let decoder = Decoder::start(&release_image(), Flavor::General, &[]);

    // Act
    let capabilities = decoder.connect().hello();

    // Assert
    assert_eq!(
        (capabilities.nvenc_probe_ok, capabilities.nvenc_sessions),
        (false, 0)
    );
    assert!(
        !decoder.logs().contains("nvenc probe"),
        "no test encode with nvenc off: {}",
        decoder.logs()
    );
    decoder.finish();
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_nvenc_on_without_a_gpu_reports_no_gpu_and_fails_the_gpu_plan_over_to_the_cpu_without_a_restart()
 {
    // Arrange
    let mut decoder = Decoder::start(&release_image(), Flavor::General, &NVENC_ON);
    let started = decoder.state();
    let job = decoder.job(&Media::new().av_mp4(true));
    let mut peer = decoder.connect();

    // Act
    let capabilities = peer.hello();
    let refused = transcode(&mut peer, &job, Encoder::Nvenc);
    let cpu = transcode(&mut peer, &job, Encoder::Cpu);

    // Assert
    assert_eq!(
        (capabilities.nvenc_probe_ok, capabilities.nvenc_sessions),
        (false, 0)
    );
    let logs = decoder.logs();
    assert!(logs.contains("nvenc probe failed"), "{logs}");
    assert!(
        logs.contains("GPU plan refused: the NVENC probe did not pass"),
        "the refusal is told apart from an encoder exit 1: {logs}"
    );
    assert_eq!(refused, ENCODER_FAILED);
    assert!(matches!(cpu, Response::TranscodeResult(_)), "{cpu:?}");
    assert_eq!(
        decoder.state().started_at,
        started.started_at,
        "a GPU plan answered EncoderFailed is not hostile-class"
    );
    let reason = logs
        .lines()
        .find(|line| line.contains("nvenc probe failed"))
        .unwrap_or_default();
    record("IT-10-20 NVENC", reason);
    decoder.finish();
}

#[test]
#[ignore = "needs DECODER_TEST_IMAGE and docker"]
fn it_10_20_with_nvenc_on_and_no_gpu_no_job_argv_names_h264_nvenc() {
    // Arrange
    let mut decoder = Decoder::start(&stub_image(), Flavor::General, &NVENC_ON);
    let gpu_job = decoder.job(&Media::new().av_mp4(true));
    let cpu_job = decoder.job(&Media::new().av_mp4(true));
    let mut peer = decoder.connect();

    // Act
    let refused = transcode(&mut peer, &gpu_job, Encoder::Nvenc);
    let cpu = transcode(&mut peer, &cpu_job, Encoder::Cpu);

    // Assert
    assert_eq!(refused, ENCODER_FAILED);
    assert!(matches!(cpu, Response::TranscodeResult(_)), "{cpu:?}");
    let gpu_log = decoder
        .scratch
        .join("_stub")
        .join(format!("{}.jsonl", gpu_job.id));
    assert!(
        !gpu_log.exists(),
        "the refused GPU plan started no child: {}",
        gpu_log.display()
    );
    let cpu_log = decoder.stub_log(&cpu_job);
    assert!(
        cpu_log.iter().any(|line| line["tool"] == "ffmpeg"),
        "{cpu_log:?}"
    );
    assert!(!cpu_log.iter().any(names_nvenc), "{cpu_log:?}");
    decoder.finish();
}
