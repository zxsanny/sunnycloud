//! ST-10-4 (AC-25, NFT-SEC-38): a killed tool leaves no large stderr, no control character and no
//! user path in the runner's log. On the `test-stubs` variant a stub writes 1 MiB of stderr made of
//! a fake secret, ANSI colour codes, carriage returns and newlines, and hangs until the wall kills
//! it. The one `media tool failed` line must hold a tail of at most 2,048 bytes of printable ASCII
//! (the escape characters replaced, not passed on), and no line of the log may hold a job or
//! scratch path, neither the runner's (`/scratch/<id>`) nor the host's; the bare job id is allowed.
//! That the line names the job by its `job_id` (10 description section 8) is the `known_failure_`
//! case below: the shared log schema has no `job_id` field yet (AZ-4402).

use std::time::Duration;

use media_shared::decoder_protocol::{DecodeError, LimitKind, Response};
use serde_json::Value;

use crate::decoder::{Decoder, Flavor, Job, stub_image};
use crate::marker::Behaviour;
use crate::peer::{greedy_limits, render};
use crate::refs::record;

const WAIT: Duration = Duration::from_secs(30);
const TAIL_CAP: usize = 2048;
/// The runner's whole log for the group: 1 MiB of stderr must not reach it.
const LOG_CAP: usize = 16 << 10;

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
    let job = decoder.job(&Behaviour::Stderr(1024).jpeg());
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
    // Paths are forbidden, the job id is not: 10 description section 8 wants it in every job line
    // (AZ-4402). The runner's view of the job (`/scratch/<id>`) and the host's must both be absent.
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

/// Recorded finding (AZ-3866): 10 description section 8 and ST-10-4 ("`job_id` only") want the
/// runner's log to name the job by its id, but the typed field set of `sc_observability`
/// (`src/shared/observability/src/logging/field.rs`) has no `job_id`, so no runner line carries
/// one. The case asserts the spec as written and stays out of the gate until the field exists.
#[test]
#[ignore = "needs DECODER_TEST_IMAGE and docker"]
fn known_failure_st_10_4_the_log_line_of_a_killed_tool_names_the_job_by_its_id() {
    // Arrange and Act
    let (decoder, job, _, line) = killed_noisy_tool();

    // Assert
    assert_eq!(line["job_id"], job.id.as_str(), "{line}");
    decoder.finish();
}
