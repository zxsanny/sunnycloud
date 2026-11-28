//! PT-10-2 (AC-11, AC-44; NFT-PERF-15, NFT-PERF-16, NFT-PERF-20): transcode speed of the 30 s
//! base clips on the general decoder (4 CPU, 4 GiB), one job at a time, on the release image.
//! Valid only on REF-CPU4 with the real base files of DS-05 and DS-06 (description section 13.5:
//! `clip-1080-sdr.base30.mp4`, `clip-4k-hlg.base30.mp4`). The case takes their paths from
//! `DECODER_DS05_BASE` and `DECODER_DS06_BASE` until the E-31/c21 manifest exists (G-10-3) and
//! fails when they are missing: the perf run of `scripts/ci/decoder-suite.sh` starts it only with
//! `DECODER_REF_HOST=REF-CPU4`; on any other host PT-10-2 is `NOT-RUN(HW-REF)` and is not run.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use media_shared::decoder_protocol::{Request, Response};
use media_shared::policy::{AudioPlan, Encoder, Plan};

use crate::common::video_assert::{assert_compliant, seconds};
use crate::common::video_ref::report_of;
use crate::decoder::{Decoder, Flavor, release_image};
use crate::peer::video_limits;
use crate::perf::{Metric, judge, refuse_the_stub_variant};
use crate::refs::record;

const WAIT: Duration = Duration::from_secs(1800);

fn base_file(variable: &str, data_set: &str) -> PathBuf {
    let path = std::env::var(variable).unwrap_or_else(|_| {
        panic!("NOT-RUN(DATA): {variable} must name the 30 s base file of {data_set} (G-10-3)")
    });
    let path = PathBuf::from(path);
    assert!(
        path.is_file(),
        "NOT-RUN(DATA): {} is not a file",
        path.display()
    );
    path
}

fn plan(tone_map: bool) -> Plan {
    Plan::Transcode {
        params_version: 1,
        encoder: Encoder::Cpu,
        scale_to_short_edge: 1080,
        tone_map,
        audio: AudioPlan::Aac,
        faststart: true,
    }
}

/// Transcodes `clip` and returns the wall time per second of media and the output/input ratio.
fn timed(decoder: &mut Decoder, clip: &Path, tone_map: bool) -> (f64, f64) {
    let job = decoder.job(&fs::read(clip).expect("read the base file"));
    let mut peer = decoder.connect();
    let started = Instant::now();
    let answer = peer.call(
        Request::Transcode {
            job_dir: job.dir(),
            plan: plan(tone_map),
            limits: video_limits(),
        },
        WAIT,
    );
    let wall = started.elapsed();
    let Response::TranscodeResult(result) = answer else {
        panic!("{}: {answer:?}", clip.display());
    };
    let audio = report_of(clip)["streams"]
        .as_array()
        .is_some_and(|streams| streams.iter().any(|stream| stream["codec_type"] == "audio"));
    assert_compliant(&job.out("result.mp4"), &result, clip, (1920, 1080), audio);
    let media = seconds(&report_of(clip));
    let input = fs::metadata(clip).expect("stat the base file").len();
    (
        wall.as_secs_f64() / media,
        result.bytes as f64 / input as f64,
    )
}

#[test]
#[ignore = "perf: REF-CPU4 and the DS-05/DS-06 base files only; NOT-RUN(HW-REF) elsewhere"]
fn pt_10_2_base_clips_transcode_within_the_speed_budgets_and_the_size_ratio() {
    // Arrange
    let image = release_image();
    refuse_the_stub_variant(&image);
    let sdr = base_file("DECODER_DS05_BASE", "DS-05");
    let hlg = base_file("DECODER_DS06_BASE", "DS-06");
    let mut decoder = Decoder::start(&image, Flavor::General, &[]);

    // Act
    let (sdr_speed, ratio) = timed(&mut decoder, &sdr, false);
    let (hlg_speed, _) = timed(&mut decoder, &hlg, true);

    // Assert
    record(
        "PT-10-2 data",
        &format!(
            "DECODER_DS05_BASE {} ({} bytes), DECODER_DS06_BASE {} ({} bytes)",
            sdr.display(),
            fs::metadata(&sdr).expect("stat the DS-05 base file").len(),
            hlg.display(),
            fs::metadata(&hlg).expect("stat the DS-06 base file").len(),
        ),
    );
    judge(
        "PT-10-2",
        &[
            Metric::at_most(
                "1080p SDR wall time per second of media (DS-05 base)",
                sdr_speed,
                "s/s",
                0.5,
                0.5,
            ),
            Metric::at_most(
                "4K HLG wall time per second of media (DS-06 base)",
                hlg_speed,
                "s/s",
                2.0,
                2.0,
            ),
            Metric::at_most(
                "output/input size ratio (DS-05 base)",
                ratio,
                "of input",
                0.20,
                0.35,
            ),
        ],
    );
    decoder.finish();
}
