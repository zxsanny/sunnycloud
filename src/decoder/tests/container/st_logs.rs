//! ST-10-4 (AC-25, NFT-SEC-38): a killed tool leaves no large stderr, no control character and no
//! user path in the runner's log. On the `test-stubs` variant a stub writes 1 MiB of stderr made of
//! a fake secret, ANSI colour codes, carriage returns and newlines, and hangs until the wall kills
//! it. The one `media tool failed` line must hold a tail of at most 2,048 bytes of printable ASCII
//! (the escape characters replaced, not passed on), and no line of the log may hold a job or
//! scratch path, neither the runner's (`/scratch/<id>`) nor the host's; the bare job id is allowed.
//! Every line the runner writes between a job's request and its reply names the job by its
//! `job_id`, and no other line carries one (10 description section 8, AZ-4402).

use std::time::Duration;

use media_shared::decoder_protocol::{DecodeError, LimitKind, Response};
use serde_json::Value;

use crate::decoder::{Decoder, Flavor, Job, stub_image};
use crate::marker::Behaviour;
use crate::peer::{greedy_limits, photo_limits, render};
use crate::refs::{pattern_jpeg, record, workdir};

const WAIT: Duration = Duration::from_secs(30);
const TAIL_CAP: usize = 2048;
/// The runner's whole log for the group: 1 MiB of stderr must not reach it.
const LOG_CAP: usize = 16 << 10;
/// The supervisor names a job's directory by the job's id (09 scratch layout), so the jobs here
/// are named by UUIDs; a name that is not one gives the job's lines no `job_id`.
const FAILING_JOB: &str = "0198d5a1-0a04-7000-8000-0000000000f1";
const PASSING_JOB: &str = "0198d5a1-0a04-7000-8000-0000000000a2";

/// Every string inside a JSON value, depth first.
fn strings(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text.as_str()],
        Value::Array(items) => items.iter().flat_map(strings).collect(),
        Value::Object(fields) => fields.values().flat_map(strings).collect(),
        _ => Vec::new(),
    }
}

/// Runs the noisy stub to its wall kill and returns the runner's log and its one failure line.
fn killed_noisy_tool() -> (Decoder, Job, String, Value) {
    let mut decoder = Decoder::start(
        &stub_image(),
        Flavor::Interactive,
        &[("SUNNYCLOUD_PHOTO_JOB_TIMEOUT", "2s")],
    );
    let before = decoder.state();
    let job = decoder.job_named(FAILING_JOB, &Behaviour::Stderr(1024).jpeg());
    let mut peer = decoder.connect();

    let answer = peer.call(render(&job, 320, greedy_limits()), WAIT);

    assert_eq!(
        answer,
        Response::Error(DecodeError::LimitExceeded {
            limit: LimitKind::Wall
        })
    );
    decoder.wait_restarted(&before, WAIT).hello();
    let logs = decoder.logs();
    let failed: Vec<&str> = logs
        .lines()
        .filter(|line| line.contains("media tool failed"))
        .collect();
    assert_eq!(failed.len(), 1, "{logs}");
    let line: Value = serde_json::from_str(failed[0]).expect("a log line is json");
    (decoder, job, logs, line)
}

/// The lines of `logs` that carry `job_id`, as one index range; panics unless they are adjacent.
fn lines_of_job(lines: &[Value], job_id: &str, logs: &str) -> std::ops::Range<usize> {
    let indices: Vec<usize> = (0..lines.len())
        .filter(|&index| lines[index]["job_id"] == job_id)
        .collect();
    let (Some(&first), Some(&last)) = (indices.first(), indices.last()) else {
        panic!("no line names job {job_id}:\n{logs}");
    };
    assert_eq!(
        indices.len(),
        last - first + 1,
        "a line inside job {job_id} does not name it:\n{logs}"
    );
    first..last + 1
}

fn messages(lines: &[Value]) -> Vec<&str> {
    lines
        .iter()
        .map(|line| line["msg"].as_str().unwrap_or_default())
        .collect()
}

#[test]
#[ignore = "needs DECODER_TEST_IMAGE and docker"]
fn st_10_4_one_mib_of_stderr_leaves_a_short_sanitised_tail_in_the_log() {
    // Arrange and Act
    let (decoder, job, logs, line) = killed_noisy_tool();

    // Assert
    let tail = strings(&line)
        .into_iter()
        .find_map(|text| text.split_once("stderr tail: ").map(|(_, tail)| tail))
        .unwrap_or_else(|| panic!("no stderr tail in {line}"));
    record(
        "ST-10-4",
        &format!(
            "1 MiB of stderr, wall kill: one log line, tail {} bytes (cap {TAIL_CAP}), whole log {} bytes; tail starts {:?}",
            tail.len(),
            logs.len(),
            &tail[..tail.len().min(120)]
        ),
    );
    assert!(tail.len() <= TAIL_CAP, "the tail is {} bytes", tail.len());
    assert!(
        tail.bytes().all(|byte| (0x20..0x7f).contains(&byte)),
        "a control character in the tail: {tail:?}"
    );
    assert!(
        tail.contains("?[31mred?[0m"),
        "the escape sequence was not replaced: {tail:?}"
    );
    assert!(
        !logs.contains('\u{1b}') && !logs.contains('\r'),
        "control characters in the log"
    );
    assert!(
        logs.len() <= LOG_CAP,
        "the log grew to {} bytes",
        logs.len()
    );
    // Paths are forbidden, the job id is not: 10 description section 8 wants it in every job line.
    // The runner's view of the job (`/scratch/<id>`) and the host's must both be absent.
    let host_paths = [
        job.path.display().to_string(),
        decoder.scratch.display().to_string(),
    ];
    assert!(
        !logs.contains("/scratch")
            && !logs.contains(&job.dir())
            && host_paths.iter().all(|path| !logs.contains(path.as_str())),
        "a job or scratch path is in the log:\n{logs}"
    );
    decoder.finish();
}

/// AZ-4402 AC-1: a job that fails with a tool error (the wall kill above, a hostile-class outcome,
/// so the runner restarts) and one that succeeds. The lines of each job are one unbroken run that
/// names it, from the tool's failure to `job finished` (written before the reply); the lines
/// around them (start-up, accepted and closed connections, the hostile outcome written after the
/// reply) name no job.
#[test]
#[ignore = "needs DECODER_TEST_IMAGE and docker"]
fn st_10_4_every_line_of_a_job_names_the_job_by_its_id_and_no_other_line_names_one() {
    // Arrange
    let work = workdir();
    let photo = pattern_jpeg(work.path(), "p.jpg", 400, 300);
    let (mut decoder, _, _, failed_line) = killed_noisy_tool();
    let passing = decoder.job_named(PASSING_JOB, &photo);
    let mut peer = decoder.connect();

    // Act
    let answer = peer.call(render(&passing, 320, photo_limits()), WAIT);
    // A next connection's answer: the runner has logged the end of this one.
    drop(peer);
    decoder.connect().hello();

    // Assert
    assert!(matches!(answer, Response::ImageResult(_)), "{answer:?}");
    assert_eq!(failed_line["job_id"], FAILING_JOB, "{failed_line}");
    let logs = decoder.logs();
    let lines: Vec<Value> = logs
        .lines()
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|_| panic!("not a json line: {line}"))
        })
        .collect();
    let failing = lines_of_job(&lines, FAILING_JOB, &logs);
    let passing_lines = lines_of_job(&lines, PASSING_JOB, &logs);
    for (range, expected) in [
        (&failing, &["media tool failed", "job finished"][..]),
        (&passing_lines, &["job finished"][..]),
    ] {
        let inside = messages(&lines[range.clone()]);
        assert!(
            expected.iter().all(|msg| inside.contains(msg)),
            "{expected:?} not among the job's lines {inside:?}"
        );
        assert!(
            range.start > 0 && range.end < lines.len(),
            "the job's lines are not between other lines:\n{logs}"
        );
    }
    assert!(
        failing.end <= passing_lines.start,
        "jobs out of order:\n{logs}"
    );
    let outside: Vec<&Value> = lines
        .iter()
        .enumerate()
        .filter(|(index, _)| !failing.contains(index) && !passing_lines.contains(index))
        .map(|(_, line)| line)
        .collect();
    assert!(
        outside.iter().all(|line| line.get("job_id").is_none()),
        "a line outside the jobs names one:\n{logs}"
    );
    let outside_messages: Vec<&str> = outside
        .iter()
        .map(|line| line["msg"].as_str().unwrap_or_default())
        .collect();
    for msg in [
        "decoder runner listening",
        "connection accepted",
        "connection closed",
        "hostile-class job outcome: the runner ends after its reply",
    ] {
        assert!(
            outside_messages.contains(&msg),
            "no `{msg}` line outside the jobs:\n{logs}"
        );
    }
    record(
        "ST-10-4",
        &format!(
            "job ids: failing job {} lines, passing job {} lines, {} other lines without an id; failing job's lines {:?}; passing job's line {}",
            failing.len(),
            passing_lines.len(),
            outside.len(),
            messages(&lines[failing.clone()]),
            lines[passing_lines.start]
        ),
    );
    decoder.finish();
}
