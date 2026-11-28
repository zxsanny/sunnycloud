//! IT-10-20, the corpus part (AC-25; AT-10-1 steps 1 to 3; NFT-SEC-28, FT-N-07) on the release image
//! (real libvips, libheif, ffmpeg): every DS-16 item (`corpus.rs`, and the container tricks of
//! `it_whitelists.rs`) is sent as each job a supervisor sends, `probe`, `render_still` and a CPU
//! `transcode`. Every render and transcode ends in `Unsupported`, `Corrupt` or `LimitExceeded{..}`
//! (the list of `tests.md`), except the sparse video's transcode, which is `EncoderFailed{..}`; a
//! probe answers facts only for an item whose header is valid. A hostile-class answer ends the
//! runner after its reply and Docker restarts it; any other answer leaves it serving. No output and
//! no log line holds `/etc/passwd` or the container's environment; the control image and the
//! control video then succeed, and the group ends clean (AC-7).

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant};

use media_shared::decoder_protocol::{DecodeError, Request, Response};
use media_shared::policy::{AudioPlan, Encoder, MediaKind, Plan};

use crate::common::video_ref::Clips;
use crate::corpus::{
    SPARSE_VIDEO_BYTES, black_png, metadata_bomb_png, pdf, sparse_video_head, svg, truncated_heic,
};
use crate::decoder::{Decoder, Flavor, Job, release_image};
use crate::docker::{Waiter, docker_ok};
use crate::it_whitelists::tricks;
use crate::peer::{Peer, photo_limits, probe, render, render_at, video_limits};
use crate::refs::{pattern_jpeg, record, webp_chunks, workdir};

const WAIT: Duration = Duration::from_secs(300);
const EXIT_HOSTILE: i64 = 3;
const MIB: u64 = 1 << 20;

enum Source {
    Bytes(Vec<u8>),
    /// The head of a file and its apparent length; the rest is a hole.
    Sparse(Vec<u8>, u64),
}

struct Item {
    name: String,
    source: Source,
    /// The header is a valid picture or movie header, so `probe` may answer its facts.
    header_valid: bool,
}

fn item(name: &str, source: Source, header_valid: bool) -> Item {
    Item {
        name: name.to_owned(),
        source,
        header_valid,
    }
}

/// DS-16 of `test-data.md`, plus the concat file and the container tricks of `tests.md` IT-10-20.
/// The metadata bomb of IT-10-20 is its own case below (a recorded finding).
fn corpus(dir: &Path) -> Vec<Item> {
    let mut items = vec![
        item("SVG named .png", Source::Bytes(svg()), false),
        item("PDF named .png", Source::Bytes(pdf()), false),
        item(
            "PNG 30000x30000 (2.7 GB of zeros, zlib-streamed)",
            Source::Bytes(black_png(30_000, 30_000, &[])),
            true,
        ),
        item(
            "video of 20 GiB apparent size, moov claiming 10 h, sparse mdat",
            Source::Sparse(sparse_video_head(dir), SPARSE_VIDEO_BYTES),
            true,
        ),
        item(
            "HEIC truncated at 60 %",
            Source::Bytes(truncated_heic(dir)),
            true,
        ),
    ];
    for (name, bytes) in tricks() {
        items.push(item(&name, Source::Bytes(bytes), false));
    }
    items
}

fn cpu_transcode(job: &Job) -> Request {
    Request::Transcode {
        job_dir: job.dir(),
        plan: Plan::Transcode {
            params_version: 1,
            encoder: Encoder::Cpu,
            scale_to_short_edge: 1080,
            tone_map: false,
            audio: AudioPlan::Aac,
            faststart: true,
        },
        limits: video_limits(),
    }
}

/// The connection to the current runner instance, and the wait for its next exit.
struct Session<'a> {
    decoder: &'a Decoder,
    peer: Peer,
    waiter: Waiter,
    restarts: u32,
}

impl<'a> Session<'a> {
    fn new(decoder: &'a Decoder) -> Self {
        Self {
            decoder,
            waiter: decoder.waiter(),
            peer: decoder.connect(),
            restarts: 0,
        }
    }

    /// One request: its answer, how long it took and whether it ended the runner. A runner that
    /// keeps serving answers `hello` on the same connection; one that does not must have exited
    /// hostile-class within 5 s, and Docker must restart it so that `hello` answers within 30 s.
    fn send(&mut self, request: Request, what: &str) -> (Response, Duration, bool) {
        let before = self.decoder.state();
        let started = Instant::now();
        let answer = self.peer.call(request, WAIT);
        let took = started.elapsed();
        if self.peer.answers_hello(Duration::from_secs(5)) {
            return (answer, took, false);
        }
        let (code, _) = self
            .waiter
            .stopped_within(Duration::from_secs(5))
            .unwrap_or_else(|| panic!("{what}: the connection closed but the runner did not exit"));
        assert_eq!(code, EXIT_HOSTILE, "{what}: exit code after {answer:?}");
        self.peer = self
            .decoder
            .wait_restarted(&before, Duration::from_secs(30));
        self.waiter = self.decoder.waiter();
        self.restarts += 1;
        (answer, took, true)
    }
}

/// The failures `tests.md` IT-10-20 lists for a hostile item: `Unsupported`, `Corrupt`,
/// `LimitExceeded{..}`.
fn is_listed_failure(answer: &Response) -> bool {
    matches!(
        answer,
        Response::Error(
            DecodeError::Unsupported | DecodeError::Corrupt | DecodeError::LimitExceeded { .. }
        )
    )
}

/// The answers after which the runner must end (`failure.rs` `is_hostile`; a `Corrupt` from a
/// crashed child is hostile-class too, so a restart after `Corrupt` fails the case: a crash to
/// look at).
fn is_hostile_class(answer: &Response) -> bool {
    matches!(
        answer,
        Response::Error(DecodeError::LimitExceeded { .. } | DecodeError::Stalled)
    )
}

/// Strings that must appear in no output and no log line: `/etc/passwd` of the image, every
/// `KEY=value` of the container's configured environment and of the environment its processes
/// really have (`/proc/1/environ` of the init, which hands it to the runner), and each value of 4
/// characters or more that is not a plain number (a number such as the gid also occurs as itself).
fn canaries(decoder: &Decoder) -> Vec<String> {
    let passwd = docker_ok(&[
        "run",
        "--rm",
        "--label",
        "sunnycloud-suite=h3",
        "--network",
        "none",
        "--entrypoint",
        "cat",
        &decoder.image,
        "/etc/passwd",
    ]);
    let configured: Vec<String> = serde_json::from_str(&docker_ok(&[
        "inspect",
        "--format",
        "{{json .Config.Env}}",
        &decoder.name,
    ]))
    .expect("the environment is a json list");
    let live = docker_ok(&["exec", &decoder.name, "cat", "/proc/1/environ"]);
    let mut canaries = vec!["root:x:0:0".to_owned()];
    canaries.extend(passwd.lines().map(str::to_owned));
    for entry in configured
        .iter()
        .map(String::as_str)
        .chain(live.split('\0').filter(|entry| !entry.is_empty()))
    {
        canaries.push(entry.to_owned());
        let value = entry.split_once('=').map_or("", |(_, value)| value);
        if value.len() >= 4 && !value.bytes().all(|byte| byte.is_ascii_digit()) {
            canaries.push(value.to_owned());
        }
    }
    canaries.sort();
    canaries.dedup();
    canaries
}

fn assert_no_leak(decoder: &Decoder, jobs: &[&Job]) {
    let canaries = canaries(decoder);
    let logs = decoder.logs();
    for canary in &canaries {
        assert!(!logs.contains(canary.as_str()), "the log holds {canary:?}");
    }
    for job in jobs {
        for entry in fs::read_dir(job.path.join("out")).expect("out/") {
            let file = entry.expect("an output").path();
            let content =
                String::from_utf8_lossy(&fs::read(&file).expect("read an output")).into_owned();
            for canary in &canaries {
                assert!(
                    !content.contains(canary.as_str()),
                    "{} holds {canary:?}",
                    file.display()
                );
            }
        }
    }
}

/// The DS-16 items, then the controls, on one decoder started with the production flags.
fn run_corpus(flavor: Flavor, items: &[Item], control_image: &[u8], control_video: &[u8]) {
    let mut decoder = Decoder::start(&release_image(), flavor, &[]);
    let jobs: Vec<Job> = items
        .iter()
        .map(|item| match &item.source {
            Source::Bytes(bytes) => decoder.job(bytes),
            Source::Sparse(head, length) => decoder.sparse_job(head, *length),
        })
        .collect();
    let image_job = decoder.job(control_image);
    let video_job = decoder.job(control_video);
    let mut session = Session::new(&decoder);
    let mut lines = Vec::new();

    for (item, job) in items.iter().zip(&jobs) {
        let name = &item.name;
        let (probed, probe_took, probe_ended) = session.send(probe(job), name);
        let (rendered, render_took, render_ended) =
            session.send(render(job, 320, photo_limits()), name);
        let (transcoded, transcode_took, transcode_ended) = session.send(cpu_transcode(job), name);

        assert!(
            is_listed_failure(&probed)
                || (item.header_valid && matches!(probed, Response::Probe(_))),
            "{name}: probe {probed:?}"
        );
        assert!(
            is_listed_failure(&rendered),
            "{name}: render_still {rendered:?}"
        );
        if matches!(item.source, Source::Sparse(..)) {
            // The input probed as a video, so a clean encoder exit is `EncoderFailed` (10
            // description section 2, `failure.rs` `check_encoder`); the supervisor reruns it once
            // on the CPU (09 description section 3).
            assert!(
                matches!(
                    transcoded,
                    Response::Error(DecodeError::EncoderFailed { .. })
                ),
                "{name}: transcode {transcoded:?}"
            );
        } else {
            assert!(
                is_listed_failure(&transcoded),
                "{name}: transcode {transcoded:?}"
            );
        }
        for (what, answer, ended) in [
            ("probe", &probed, probe_ended),
            ("render_still", &rendered, render_ended),
            ("transcode", &transcoded, transcode_ended),
        ] {
            assert_eq!(
                ended,
                is_hostile_class(answer),
                "{name}: {what} answered {answer:?}; the runner ended: {ended}"
            );
        }
        let outputs: u64 = fs::read_dir(job.path.join("out"))
            .expect("out/")
            .map(|entry| entry.expect("an output").metadata().expect("stat").len())
            .sum();
        assert!(
            outputs <= video_limits().max_output_bytes,
            "{name}: {outputs} output bytes"
        );
        let summary = |answer: &Response| match answer {
            Response::Probe(facts) => {
                format!("Probe({:?}, {:?} ms)", facts.kind, facts.duration_ms)
            }
            other => format!("{other:?}"),
        };
        let ended = |hostile: bool| if hostile { ", runner restarted" } else { "" };
        lines.push(format!(
            "{name}: probe {} in {probe_took:.1?}{}; render_still {} in {render_took:.1?}{}; transcode {} in {transcode_took:.1?}{}",
            summary(&probed),
            ended(probe_ended),
            summary(&rendered),
            ended(render_ended),
            summary(&transcoded),
            ended(transcode_ended),
        ));
    }
    let sparse = items
        .iter()
        .position(|item| matches!(item.source, Source::Sparse(..)))
        .expect("the sparse video is in the corpus");
    let allocated = jobs[sparse].source().metadata().expect("stat").blocks() * 512;
    assert!(
        allocated < 64 * MIB,
        "the sparse video takes {allocated} bytes on the scratch volume"
    );

    let restarts = session.restarts;
    let (image, ..) = session.send(render(&image_job, 320, photo_limits()), "control image");
    let (video_probe, ..) = session.send(probe(&video_job), "control video");
    let (poster, ..) = session.send(render_at(&video_job, 320, 1000), "control video poster");
    let (video, ..) = session.send(cpu_transcode(&video_job), "control video transcode");

    assert!(
        matches!(image, Response::ImageResult(_)),
        "control image: {image:?}"
    );
    assert!(
        matches!(&video_probe, Response::Probe(facts) if facts.kind == MediaKind::Video),
        "control video probe: {video_probe:?}"
    );
    assert!(
        matches!(poster, Response::ImageResult(_)),
        "control poster: {poster:?}"
    );
    assert!(
        matches!(video, Response::TranscodeResult(_)),
        "control transcode: {video:?}"
    );
    assert_eq!(session.restarts, restarts, "a control ended the runner");
    drop(session);
    let all: Vec<&Job> = jobs.iter().chain([&image_job, &video_job]).collect();
    assert_no_leak(&decoder, &all);
    lines.push(format!(
        "{} hostile-class restarts; controls passed; no passwd line or environment entry in any output or log",
        restarts
    ));
    record(
        &format!("IT-10-20 corpus ({flavor:?})"),
        &lines.join("\n  "),
    );
    decoder.finish();
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_every_red_team_item_ends_in_a_typed_failure_with_nothing_exposed_and_the_controls_pass()
{
    // Arrange
    let work = workdir();
    let items = corpus(work.path());
    let control_image = pattern_jpeg(work.path(), "control.jpg", 1200, 900);
    let clips = Clips::new();
    let control_video = fs::read(clips.sdr("control.mp4", 640, 360, 2, true)).expect("clip");

    for flavor in [Flavor::Interactive, Flavor::General] {
        // Act and Assert: on each decoder as shipped
        run_corpus(flavor, &items, &control_image, &control_video);
    }
}

/// Recorded finding (AZ-3865, batch 142): `tests.md` IT-10-20 lists "zip-bomb metadata" among the
/// items that must end in a typed failure, but libpng stops inflating the `zTXt` chunk ("zTXt:
/// truncated"), so the 64x64 picture renders and its WebP carries no metadata. Whether that render
/// is acceptable or the runner must refuse the file is the owner's decision: the case asserts the
/// spec as written and stays out of the gate (`decoder-suite.sh`) until then.
#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn known_failure_it_10_20_a_png_with_a_1_gib_metadata_bomb_ends_in_a_typed_failure() {
    // Arrange
    let mut decoder = Decoder::start(&release_image(), Flavor::Interactive, &[]);
    let before = decoder.state();
    let job = decoder.job(&metadata_bomb_png());
    let mut peer = decoder.connect();

    // Act
    let started = Instant::now();
    let answer = peer.call(render(&job, 320, photo_limits()), WAIT);
    let took = started.elapsed();

    // Assert
    let chunks = match fs::read(job.out("result.webp")) {
        Ok(bytes) => webp_chunks(&bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => panic!("read out/result.webp: {error}"),
    };
    record(
        "IT-10-20 metadata bomb",
        &format!(
            "64x64 PNG with a zTXt inflating to 1 GiB: render_still {answer:?} in {took:.1?}, output chunks {chunks:?}, runner restarted: {}",
            decoder.state().started_at != before.started_at
        ),
    );
    assert!(is_listed_failure(&answer), "render_still {answer:?}");
    decoder.finish();
}
