//! PT-10-3 (AC-45, NFT-PERF-21): what an idle runner costs and how regularly it says `Alive`, on
//! the release general decoder (4 CPU, 4 GiB) with the production timings (`decoder_alive_interval`
//! 5 s, `decoder_watchdog` 20 s, `decoder_stall_kill` 90 s, memory poll 1 s). Three phases on one
//! runner: 10 minutes idle with the supervisor's connection open (cgroup CPU time over the window);
//! a transcode of at least 60 s (the gaps between `Alive` events); then 100 jobs, 50 photo renders
//! and 50 short transcodes (the runner's resident memory before and after). The bounds count only
//! on REF-CPU4 (`perf.rs`).
//!
//! The long transcode is a 4K HLG clip made by the harness, tone-mapped on one CPU: slow work from
//! a small file. A run shorter than 60 s sets the length of the next from its own speed, so the
//! measured job lasts about 90 s on any host; the case fails when four runs stayed under 60 s.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use media_shared::decoder_protocol::{Event, Reply, Request, Response};
use media_shared::policy::{AudioPlan, Encoder, Plan};

use crate::common::Received;
use crate::common::video_ref::Clips;
use crate::decoder::{Decoder, Flavor, Job, release_image};
use crate::host::{cpu_time, rss};
use crate::peer::{Peer, photo_limits, render, video_limits};
use crate::perf::{Metric, judge, refuse_the_stub_variant};
use crate::refs::{make_clip, pattern_jpeg, record, workdir};

const PRODUCTION_TIMINGS: [(&str, &str); 4] = [
    ("SUNNYCLOUD_DECODER_ALIVE_INTERVAL", "5s"),
    ("SUNNYCLOUD_DECODER_WATCHDOG", "20s"),
    ("SUNNYCLOUD_DECODER_STALL_KILL", "90s"),
    ("SUNNYCLOUD_DECODER_MEMORY_POLL_INTERVAL", "1s"),
];
const IDLE: Duration = Duration::from_secs(600);
const SAMPLE: Duration = Duration::from_secs(30);
const LONG_JOB: Duration = Duration::from_secs(60);
const AIMED_JOB_SECONDS: f64 = 90.0;
const ATTEMPTS: usize = 4;
const MAX_CLIP_SECONDS: u64 = 600;
const JOBS: usize = 100;
const WAIT: Duration = Duration::from_secs(900);
const MIB: f64 = 1024.0 * 1024.0;

/// A 3840x2160 10 fps HEVC Main10 clip tagged HLG BT.2020, with AAC, `seconds` long.
fn hlg_clip(dir: &Path, seconds: u64) -> PathBuf {
    let video = format!("testsrc2=s=3840x2160:r=10:d={seconds}");
    let sine = format!("sine=duration={seconds}");
    make_clip(
        dir,
        &format!("hlg-{seconds}.mp4"),
        &["-f", "lavfi", "-i", &video, "-f", "lavfi", "-i", &sine],
        &[
            "-vf",
            "format=yuv420p10le",
            "-c:v",
            "libx265",
            "-preset",
            "ultrafast",
            "-x265-params",
            "colorprim=bt2020:transfer=arib-std-b67:colormatrix=bt2020nc:log-level=error",
            "-c:a",
            "aac",
        ],
    )
}

fn transcode(job: &Job, tone_map: bool, cpu: u32) -> Request {
    let mut limits = video_limits();
    limits.cpu = cpu;
    Request::Transcode {
        job_dir: job.dir(),
        plan: Plan::Transcode {
            params_version: 1,
            encoder: Encoder::Cpu,
            scale_to_short_edge: 1080,
            tone_map,
            audio: AudioPlan::Aac,
            faststart: true,
        },
        limits,
    }
}

/// The job's answer, its wall time and the moments its `Alive` events arrived.
fn run_with_events(peer: &mut Peer, request: Request) -> (Response, Duration, Vec<Duration>) {
    let started = Instant::now();
    peer.send(request);
    let mut alive = Vec::new();
    loop {
        match peer.next_reply(WAIT) {
            Received::Reply(Reply::Event(Event::Alive)) => alive.push(started.elapsed()),
            Received::Reply(Reply::Event(Event::Progress { .. })) => {}
            Received::Reply(Reply::Response(response)) => {
                return (response, started.elapsed(), alive);
            }
            other => panic!("expected the job's answer, got {other:?}"),
        }
    }
}

/// Phase 1: CPU used by the idle container over [`IDLE`], as a share of one CPU, sampled every
/// 30 s so that a stopped runner shows at once.
fn idle_share(decoder: &Decoder) -> f64 {
    let before = decoder.state();
    let (start, used_before) = (Instant::now(), cpu_time(&decoder.name));
    while start.elapsed() < IDLE {
        thread::sleep(SAMPLE.min(IDLE.saturating_sub(start.elapsed())));
        let used = cpu_time(&decoder.name).saturating_sub(used_before);
        eprintln!(
            "PT-10-3 idle {:>4.0} s of {} s: CPU used {used:.3?}",
            start.elapsed().as_secs_f64(),
            IDLE.as_secs()
        );
        assert_eq!(decoder.state(), before, "the idle runner restarted");
    }
    let used = cpu_time(&decoder.name).saturating_sub(used_before);
    used.as_secs_f64() / start.elapsed().as_secs_f64()
}

/// Phase 2: the gaps between `Alive` events of a transcode that lasts at least [`LONG_JOB`]. The
/// first run takes a 10 s clip; a run that ends sooner sets the length of the next from its own
/// speed, so the last run lasts about [`AIMED_JOB_SECONDS`] on any host.
fn alive_gaps(decoder: &mut Decoder, peer: &mut Peer, dir: &Path) -> (Vec<f64>, Duration, u64) {
    let mut seconds = 10_u64;
    for _ in 0..ATTEMPTS {
        let job = decoder.job(&fs::read(hlg_clip(dir, seconds)).expect("clip"));
        let (answer, wall, alive) = run_with_events(peer, transcode(&job, true, 1));
        assert!(matches!(answer, Response::TranscodeResult(_)), "{answer:?}");
        if wall < LONG_JOB {
            let scaled = seconds as f64 * AIMED_JOB_SECONDS / wall.as_secs_f64();
            seconds = (scaled.ceil() as u64).clamp(seconds + 1, MAX_CLIP_SECONDS);
            continue;
        }
        assert!(
            alive.len() >= 10,
            "{} Alive events in {wall:?}",
            alive.len()
        );
        let gaps: Vec<f64> = std::iter::once(Duration::ZERO)
            .chain(alive.iter().copied())
            .collect::<Vec<_>>()
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).as_secs_f64())
            .collect();
        return (gaps, wall, seconds);
    }
    panic!("no transcode of up to {seconds} s of 4K HLG lasted {LONG_JOB:?} in {ATTEMPTS} runs");
}

/// Phase 3: the runner's resident memory before and after 50 photo renders and 50 transcodes.
fn memory_growth(decoder: &mut Decoder, peer: &mut Peer, dir: &Path) -> (u64, u64) {
    let photo = pattern_jpeg(dir, "photo.jpg", 1200, 900);
    let clips = Clips::new();
    let clip = fs::read(clips.sdr("short.mp4", 320, 240, 1, true)).expect("clip");
    let pid = decoder.runner_pid();
    let before = rss(pid).expect("the runner's VmRSS");
    for index in 0..JOBS {
        let answer = if index % 2 == 0 {
            let job = decoder.job(&photo);
            peer.call(render(&job, 320, photo_limits()), WAIT)
        } else {
            let job = decoder.job(&clip);
            peer.call(transcode(&job, false, 4), WAIT)
        };
        assert!(
            matches!(
                answer,
                Response::ImageResult(_) | Response::TranscodeResult(_)
            ),
            "job {index}: {answer:?}"
        );
    }
    assert_eq!(decoder.runner_pid(), pid, "the runner restarted");
    (before, rss(pid).expect("the runner's VmRSS"))
}

#[test]
#[ignore = "perf: needs DECODER_IMAGE and docker, about 14 minutes; the bounds count on REF-CPU4 only"]
fn pt_10_3_an_idle_runner_is_quiet_says_alive_on_time_and_does_not_grow_over_100_jobs() {
    // Arrange
    let image = release_image();
    refuse_the_stub_variant(&image);
    let work = workdir();
    let mut decoder = Decoder::start(&image, Flavor::General, &PRODUCTION_TIMINGS);
    let mut peer = decoder.connect();
    peer.hello();

    // Act
    let idle = idle_share(&decoder);
    let (gaps, wall, seconds) = alive_gaps(&mut decoder, &mut peer, work.path());
    let (before, after) = memory_growth(&mut decoder, &mut peer, work.path());

    // Assert
    let largest = gaps.iter().copied().fold(0.0, f64::max);
    let smallest = gaps.iter().copied().fold(f64::MAX, f64::min);
    let growth = after.saturating_sub(before) as f64 / MIB;
    record(
        "PT-10-3 data",
        &format!(
            "idle {} s; transcode of {seconds} s of 4K HLG tone-mapped on 1 CPU lasted {wall:.1?} with {} Alive gaps from {smallest:.3} s to {largest:.3} s (target 5 s +/- 0.5 s); runner VmRSS {:.1} MiB before and {:.1} MiB after {JOBS} jobs",
            IDLE.as_secs(),
            gaps.len(),
            before as f64 / MIB,
            after as f64 / MIB,
        ),
    );
    judge(
        "PT-10-3",
        &[
            Metric::at_most(
                "idle CPU over 10 minutes, share of one CPU",
                idle * 100.0,
                "%",
                0.5,
                2.0,
            ),
            Metric::at_most(
                "largest gap between Alive events during the transcode",
                largest,
                "s",
                5.5,
                6.0,
            ),
            // The spec gives 5 s +/- 0.5 s as the target and a failure threshold only above (6 s).
            Metric::at_least(
                "smallest gap between Alive events during the transcode",
                smallest,
                "s",
                4.5,
                None,
            ),
            Metric::at_most(
                "runner memory growth over 100 jobs",
                growth,
                "MiB",
                20.0,
                100.0,
            ),
        ],
    );
    decoder.finish();
}
