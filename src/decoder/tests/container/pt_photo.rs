//! PT-10-1 (AC-10, NFT-PERF-13): photo render latency on a warm runner with the interactive
//! limits (2 CPU, 2 GiB, tmpfs scratch), on the release image. One slot, sequential jobs: 100
//! JPEG then 20 HEIC of 12 MP, each probed, then rendered at 1440 px and at 320 px; a pair is the
//! two renders of one photo. The bounds count only on REF-CPU4 (`perf.rs`).
//!
//! DS-03 (`gen_photos.py`, E-31/c21) does not exist yet, so the harness makes 12 MP stand-ins with
//! its own tools by the DS-03 recipe: 4000x3000 JPEGs at about q85 (ffmpeg) whose pixels carry
//! seeded noise over a test pattern, so they compress like photos (several MB each), and HEICs of
//! the same pictures made as a phone makes them (`heif-enc` of the host's libheif, package
//! `libheif-examples`: an HEVC grid of 512 px tiles, q 50, a 320 px thumbnail). Ten JPEGs and four
//! HEICs are made and each is copied into its own job directories to reach 100 and 20 jobs: the
//! runner keeps no state between jobs, so a copy costs what a new photo of the same content costs.
//! Running on DS-03 is `NOT-RUN(DATA)` until it exists.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use media_shared::decoder_protocol::Response;

use crate::common::media::run_tool;
use crate::decoder::{Decoder, Flavor, release_image};
use crate::peer::{Peer, photo_limits, probe, render};
use crate::perf::{Metric, judge, percentile, refuse_the_stub_variant};
use crate::refs::{text, workdir};

const WAIT: Duration = Duration::from_secs(120);
const JPEG_JOBS: usize = 100;
const HEIC_JOBS: usize = 20;
const DISTINCT_JPEGS: u32 = 10;
const DISTINCT_HEICS: u32 = 4;

/// A 4000x3000 JPEG (ffmpeg `mjpeg` at `-q:v 3`, about q85) of the test pattern under seeded noise.
fn noisy_jpeg(dir: &Path, seed: u32) -> Vec<u8> {
    let path = dir.join(format!("photo-{seed}.jpg"));
    let noise = format!("noise=alls=24:allf=u:all_seed={seed}");
    run_tool(
        "ffmpeg",
        &[
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=4000x3000",
            "-vf",
            &noise,
            "-frames:v",
            "1",
            "-q:v",
            "3",
            text(&path),
        ],
    );
    fs::read(path).expect("read the generated JPEG")
}

/// The HEIC of the same picture as a phone writes it, by the DS-03 recipe (`heif-enc` of the host's
/// libheif, `libheif-examples`): an HEVC grid of 512 px tiles at q 50 with a 320 px thumbnail.
fn noisy_heic(dir: &Path, seed: u32, jpeg: &[u8]) -> Vec<u8> {
    let (source, out) = (
        dir.join(format!("heic-{seed}.jpg")),
        dir.join(format!("photo-{seed}.heic")),
    );
    fs::write(&source, jpeg).expect("write the HEIC source");
    run_tool(
        "heif-enc",
        &[
            "-q",
            "50",
            "--cut-tiles",
            "512",
            "-t",
            "320",
            "-o",
            text(&out),
            text(&source),
        ],
    );
    fs::read(out).expect("read the generated HEIC")
}

struct Timings {
    probes: Vec<Duration>,
    pairs: Vec<Duration>,
}

/// Probes, then renders at 1440 and 320 px, each photo in turn; every answer must be a result.
fn run_set(decoder: &mut Decoder, peer: &mut Peer, photos: &[Vec<u8>], jobs: usize) -> Timings {
    let mut timings = Timings {
        probes: Vec::with_capacity(jobs),
        pairs: Vec::with_capacity(jobs),
    };
    for index in 0..jobs {
        let photo = &photos[index % photos.len()];
        let job = decoder.job(photo);
        let started = Instant::now();
        let probed = peer.call(probe(&job), WAIT);
        timings.probes.push(started.elapsed());
        assert!(
            matches!(probed, Response::Probe(_)),
            "job {index}: {probed:?}"
        );
        let mut pair = Duration::ZERO;
        for (edge, long) in [(1440, 1440), (320, 320)] {
            let started = Instant::now();
            let answer = peer.call(render(&job, edge, photo_limits()), WAIT);
            pair += started.elapsed();
            let Response::ImageResult(result) = answer else {
                panic!("job {index} at {edge} px: {answer:?}");
            };
            assert_eq!(result.width.max(result.height), long, "job {index}");
        }
        timings.pairs.push(pair);
        // Removed now so that the tmpfs scratch holds one job at a time, as in production.
        fs::remove_dir_all(&job.path).expect("remove the job tree");
    }
    timings
}

fn seconds(duration: Duration) -> f64 {
    duration.as_secs_f64()
}

#[test]
#[ignore = "perf: needs DECODER_IMAGE and docker; the bounds count on REF-CPU4 only"]
fn pt_10_1_jpeg_and_heic_pairs_and_probes_on_the_interactive_limits() {
    // Arrange
    let image = release_image();
    refuse_the_stub_variant(&image);
    let work = workdir();
    let jpegs: Vec<Vec<u8>> = (0..DISTINCT_JPEGS)
        .map(|seed| noisy_jpeg(work.path(), seed))
        .collect();
    let heics: Vec<Vec<u8>> = (0..DISTINCT_HEICS)
        .map(|seed| noisy_heic(work.path(), seed, &jpegs[seed as usize]))
        .collect();
    let mut decoder = Decoder::start(&image, Flavor::Interactive, &[]);
    let before = decoder.state();
    let mut peer = decoder.connect();
    // Warm: one job of each kind before the timed sets.
    run_set(&mut decoder, &mut peer, &jpegs, 1);
    run_set(&mut decoder, &mut peer, &heics, 1);

    // Act
    let jpeg = run_set(&mut decoder, &mut peer, &jpegs, JPEG_JOBS);
    let heic = run_set(&mut decoder, &mut peer, &heics, HEIC_JOBS);

    // Assert
    assert_eq!(
        decoder.state(),
        before,
        "the runner restarted during the run"
    );
    let probes: Vec<Duration> = jpeg.probes.iter().chain(&heic.probes).copied().collect();
    let sizes = |photos: &[Vec<u8>]| {
        photos.iter().map(Vec::len).sum::<usize>() as f64 / photos.len() as f64 / 1e6
    };
    judge(
        "PT-10-1",
        &[
            Metric::at_most(
                "JPEG pair p95 (12 MP, 1440 then 320 px)",
                seconds(percentile(&jpeg.pairs, 95)),
                "s",
                0.6,
                2.0,
            ),
            Metric::at_most(
                "JPEG pair p50",
                seconds(percentile(&jpeg.pairs, 50)),
                "s",
                0.6,
                2.0,
            ),
            Metric::at_most(
                "HEIC pair p95 (12 MP, 1440 then 320 px)",
                seconds(percentile(&heic.pairs, 95)),
                "s",
                1.5,
                3.0,
            ),
            Metric::at_most(
                "HEIC pair p50",
                seconds(percentile(&heic.pairs, 50)),
                "s",
                1.5,
                3.0,
            ),
            Metric::at_most(
                "probe p95 (all 120)",
                percentile(&probes, 95).as_secs_f64() * 1000.0,
                "ms",
                30.0,
                100.0,
            ),
        ],
    );
    crate::refs::record(
        "PT-10-1 data",
        &format!(
            "SYNTHETIC stand-ins for DS-03 (NOT-RUN(DATA)): {DISTINCT_JPEGS} JPEGs of {:.1} MB on average copied to {JPEG_JOBS} jobs, {DISTINCT_HEICS} HEICs of {:.1} MB copied to {HEIC_JOBS} jobs, 4000x3000 each",
            sizes(&jpegs),
            sizes(&heics)
        ),
    );
    decoder.finish();
}
