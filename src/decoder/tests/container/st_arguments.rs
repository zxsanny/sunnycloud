//! ST-10-2 (AC-25): children get a fixed argv, no shell and a cleared environment, whatever the
//! job directory is called, and a malformed `Plan` or `max_edge` never reaches a child.
//!
//! On the `test-stubs` variant (each tool, and each shell, logs its argv, environment and parent,
//! then runs the real program) a photo render and a CPU transcode run in a plain job directory and
//! in directories whose names hold spaces, `;`, `$(..)`, backticks, quotes and redirections. Every
//! logged call must equal the golden file `tests/fixtures/st_10_2_golden_argv.json` (tool, argv and
//! the exact environment, by job kind), carry the S5 whitelists and the stream mapping and name no
//! job directory; nothing a shell would have run exists afterwards. What proves that no shell ran:
//! the variant's `sh`, `dash` and `bash` are the logging stub, so a shell started in a job
//! directory adds its own line, which the golden match and an explicit check refuse (a control run
//! of `sh` in a job directory shows that such a line is written); and a shell would also change the
//! exact environment (`dash` exports `PWD` even into an empty environment). The logged parent is
//! `decoder-runner` too, a weaker sign: `sh -c 'tool ..'` execs its last command, so it would not
//! show there. The environment of the image profile (`VIPS_CONCURRENCY`, `VIPS_BLOCK_UNTRUSTED=1`)
//! and of the video profile (empty) is part of the golden file. On the release image a `Plan` with
//! a free-form field or a free-form plan, and `max_edge` -1, 0 and 100000, each answer
//! `ProtocolViolation` (or close) and end the runner with exit code 2.

use std::fs;
use std::path::Path;
use std::time::Duration;

use media_shared::decoder_protocol::{DecodeError, Message, Reply, Request, Response};
use media_shared::policy::{AudioPlan, Encoder, Plan};
use serde_json::{Value, json};

use crate::common::Received;
use crate::common::video_ref::Clips;
use crate::decoder::{Decoder, Flavor, Job, release_image, stub_image};
use crate::docker::docker_ok;
use crate::peer::{Peer, photo_limits, render, video_limits};
use crate::refs::{pattern_jpeg, record, workdir};
use crate::stub_log::env_of;

const WAIT: Duration = Duration::from_secs(60);
const EXIT_VIOLATION: i64 = 2;
/// Job directory names a shell would act on. A component cannot hold `/` or NUL.
const HOSTILE_NAMES: [&str; 2] = [
    "job a;b $(touch pwned) `touch pwned2`",
    "job 'q' \"dq\" |&<> ${IFS}x",
];

fn golden() -> Value {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/st_10_2_golden_argv.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read the golden argv file"))
        .expect("the golden argv file is json")
}

fn transcode(job: &Job) -> Request {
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

const SHELLS: [&str; 3] = ["sh", "dash", "bash"];

/// The logged calls of a job as the golden file holds them: tool, argv without the program path,
/// environment sorted by name. No call may be a shell, and the runner is each call's parent.
fn calls(decoder: &Decoder, job: &Job) -> Vec<Value> {
    decoder
        .stub_log(job)
        .iter()
        .map(|line| {
            let tool = line["tool"].as_str().expect("tool");
            assert!(!SHELLS.contains(&tool), "{}: a shell ran: {line}", job.id);
            assert_eq!(line["parent"], "decoder-runner", "{}: {line}", job.id);
            let env: Vec<Value> = env_of(line)
                .into_iter()
                .map(|(name, value)| json!([name, value]))
                .collect();
            let argv: Vec<Value> = line["argv"].as_array().expect("argv")[1..].to_vec();
            json!({"tool": tool, "argv": argv, "env": env})
        })
        .collect()
}

/// The control of the shell proof: `sh` started by hand inside a job directory of the variant
/// writes its own line to that job's argv log.
fn assert_a_shell_in_a_job_directory_is_logged(decoder: &mut Decoder) {
    let control = decoder.empty_job_named("shell-control");
    let out = format!("{}/out", control.dir());
    docker_ok(&[
        "exec",
        "--workdir",
        &out,
        &decoder.name,
        "sh",
        "-c",
        "exit 0",
    ]);
    let tools: Vec<String> = decoder
        .stub_log(&control)
        .iter()
        .map(|line| line["tool"].as_str().expect("tool").to_owned())
        .collect();
    assert_eq!(tools, ["sh"], "the variant's sh is not the logging stub");
}

fn argv_text(call: &Value) -> Vec<String> {
    call["argv"]
        .as_array()
        .expect("argv")
        .iter()
        .map(|arg| arg.as_str().expect("an argument is text").to_owned())
        .collect()
}

fn has_pair(argv: &[String], flag: &str, value: Option<&str>) -> bool {
    argv.windows(2)
        .any(|pair| pair[0] == flag && value.is_none_or(|value| pair[1] == value))
}

/// The flags ST-10-2 names on every ffmpeg and ffprobe call, and the mapping of the encode.
fn assert_video_flags(calls: &[Value]) {
    for call in calls {
        let argv = argv_text(call);
        let tool = call["tool"].as_str().expect("a logged call names its tool");
        if tool != "ffmpeg" && tool != "ffprobe" {
            continue;
        }
        assert!(
            has_pair(&argv, "-protocol_whitelist", Some("file")),
            "{argv:?}"
        );
        assert!(has_pair(&argv, "-format_whitelist", None), "{argv:?}");
        assert!(has_pair(&argv, "-codec_whitelist", None), "{argv:?}");
        if tool == "ffmpeg" {
            assert!(argv.contains(&"-nostdin".to_owned()), "{argv:?}");
            assert!(has_pair(&argv, "-map_metadata", Some("-1")), "{argv:?}");
            assert!(has_pair(&argv, "-map", Some("0:v:0")), "{argv:?}");
            assert!(has_pair(&argv, "-map", Some("0:a:0?")), "{argv:?}");
            assert_eq!(
                argv.iter().filter(|arg| *arg == "-map").count(),
                2,
                "first video and first audio only: {argv:?}"
            );
        }
    }
}

/// Every file name under `dir`, recursively.
fn names_under(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).expect("read a scratch directory") {
        let entry = entry.expect("a directory entry");
        names.push(entry.file_name().to_string_lossy().into_owned());
        if entry.file_type().expect("file type").is_dir() {
            names.extend(names_under(&entry.path()));
        }
    }
    names
}

#[test]
#[ignore = "needs DECODER_TEST_IMAGE and docker"]
fn st_10_2_hostile_job_dir_names_leave_the_golden_argv_and_environment_unchanged_and_start_no_shell()
 {
    // Arrange
    let work = workdir();
    let photo = pattern_jpeg(work.path(), "p.jpg", 800, 600);
    let clips = Clips::new();
    let clip = fs::read(clips.sdr("c.mp4", 640, 360, 1, true)).expect("clip");
    let golden = golden();
    let mut decoder = Decoder::start(&stub_image(), Flavor::General, &[]);
    let mut peer = decoder.connect();
    let names: Vec<String> = std::iter::once("job-plain".to_owned())
        .chain(HOSTILE_NAMES.iter().map(|name| (*name).to_owned()))
        .collect();
    let mut lines = Vec::new();

    for name in &names {
        // Act
        let still = decoder.job_named(&format!("{name} photo"), &photo);
        let video = decoder.job_named(&format!("{name} video"), &clip);
        let rendered = peer.call(render(&still, 320, photo_limits()), WAIT);
        let transcoded = peer.call(transcode(&video), WAIT);

        // Assert
        assert!(
            matches!(rendered, Response::ImageResult(_)),
            "{name}: {rendered:?}"
        );
        assert!(
            matches!(transcoded, Response::TranscodeResult(_)),
            "{name}: {transcoded:?}"
        );
        for (kind, job) in [("photo", &still), ("transcode", &video)] {
            let calls = calls(&decoder, job);
            if name == "job-plain" {
                // What the golden file is compared with, so that a deliberate change can renew it.
                record(
                    &format!("ST-10-2 {kind} calls"),
                    &Value::Array(calls.clone()).to_string(),
                );
            }
            assert_eq!(
                Value::Array(calls.clone()),
                golden[kind],
                "{name}: the {kind} calls differ from the golden file"
            );
            assert_video_flags(&calls);
            for arg in calls.iter().flat_map(argv_text) {
                assert!(
                    !arg.contains("/scratch") && !arg.contains(job.id.as_str()),
                    "{name}: a job directory in the argument {arg:?}"
                );
            }
            lines.push(format!(
                "{name:?} {kind}: {} calls equal the golden file",
                calls.len()
            ));
        }
    }
    assert_a_shell_in_a_job_directory_is_logged(&mut decoder);
    let left = names_under(&decoder.scratch);
    assert!(
        left.iter()
            .all(|file| !file.starts_with("pwned") && file != "x"),
        "a shell ran: {left:?}"
    );
    record("ST-10-2 argv", &lines.join("\n  "));
    decoder.finish();
}

/// A render request with `max_edge` replaced, or a transcode whose plan is changed, as raw JSON.
fn malformed(job: &Job) -> Vec<(&'static str, Value)> {
    let render = serde_json::to_value(Message::Request(render(job, 320, photo_limits())))
        .expect("a request is json");
    let mut cases = Vec::new();
    for (name, edge) in [
        ("max_edge -1", json!(-1)),
        ("max_edge 0", json!(0)),
        ("max_edge 100000", json!(100_000)),
    ] {
        let mut value = render.clone();
        value["request"]["render_still"]["max_edge"] = edge;
        cases.push((name, value));
    }
    let transcode = serde_json::to_value(Message::Request(transcode(job))).expect("json");
    let mut extra = transcode.clone();
    extra["request"]["transcode"]["plan"]["transcode"]["ffmpeg_args"] =
        json!("-f concat -safe 0 -i /etc/passwd");
    cases.push(("plan with a free-form field", extra));
    let mut free = transcode;
    free["request"]["transcode"]["plan"] = json!("-i /etc/passwd -f null -");
    cases.push(("free-form plan", free));
    cases
}

/// Sends one malformed request: the answer is a violation or a close, the runner exits with
/// code 2 within 5 s, and Docker restarts it.
fn refused(decoder: &Decoder, name: &str, payload: &Value) -> Peer {
    let before = decoder.state();
    let waiter = decoder.waiter();
    let mut peer = decoder.connect();
    peer.send_payload(&serde_json::to_vec(payload).expect("encode"));
    match peer.next_response(Duration::from_secs(5)) {
        Received::Reply(Reply::Response(response)) => assert_eq!(
            response,
            Response::Error(DecodeError::ProtocolViolation),
            "{name}"
        ),
        Received::Closed => {}
        other => panic!("{name}: neither a violation reply nor a close: {other:?}"),
    }
    let (code, _) = waiter
        .stopped_within(Duration::from_secs(5))
        .unwrap_or_else(|| panic!("{name}: the runner did not exit within 5 s"));
    assert_eq!(code, EXIT_VIOLATION, "{name}");
    decoder.wait_restarted(&before, Duration::from_secs(30))
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn st_10_2_a_free_form_plan_and_a_max_edge_of_minus_1_0_or_100000_are_protocol_violations() {
    // Arrange
    let work = workdir();
    let mut decoder = Decoder::start(&release_image(), Flavor::Interactive, &[]);
    let job = decoder.job(&pattern_jpeg(work.path(), "p.jpg", 800, 600));

    for (name, payload) in malformed(&job) {
        // Act and Assert
        let mut again = refused(&decoder, name, &payload);
        again.hello();
    }

    // The job directory was never touched by a child.
    assert!(
        !job.work().exists()
            && fs::read_dir(job.path.join("out"))
                .expect("out/")
                .next()
                .is_none()
    );
    decoder.finish();
}
