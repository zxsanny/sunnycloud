//! AZ-4405 (09 section 8): every line the slot loop writes for a job carries its `job_id`, `kind`, `attempt` and
//! `slot`, the failure line also its `err_code`; lines outside a job carry none of them, and no line holds a
//! scratch path, the socket path or the content hash.

mod api_support;
mod slot_support;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use media_shared::decoder_protocol::DecodeError;
use media_shared::types::{Disposition, FailureReport, JobKind};
use sc_clock::{ManualClock, Timestamp};
use sc_observability::{Component, LineSink, LogConfig, LogFormat, subscriber};
use serde_json::Value;
use slot_support::{Answer, Entry, Rig, ScriptedApi, photo_probe};
use sunnycloud_worker::{JobEnd, SlotName};
use uuid::Uuid;

const WORKER: &str = "worker-logs";
const JOB_FIELDS: [&str; 5] = ["job_id", "kind", "attempt", "slot", "err_code"];

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Lines {
    /// The lines written since the last call.
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl LineSink for Lines {
    fn write_line(&self, line: &str) -> io::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_owned());
        Ok(())
    }
}

fn parse(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|line| serde_json::from_str(line).expect("one JSON object per line"))
        .collect()
}

fn msg(line: &Value) -> &str {
    line["msg"].as_str().unwrap_or_default()
}

/// The lines of one `run_one`: those before the first line of the job carry no job field (the gate, the claim);
/// every line from the first one on carries the job's id, kind, attempt and slot. Returns the job's lines.
fn job_lines<'a>(window: &'a [Value], job_id: Uuid, attempt: u32, outside: &[&str]) -> &'a [Value] {
    let first = window
        .iter()
        .position(|line| line.get("job_id").is_some())
        .expect("the job wrote a line");
    for line in &window[..first] {
        assert!(outside.contains(&msg(line)), "unexpected line: {line}");
        for field in JOB_FIELDS {
            assert!(line.get(field).is_none(), "{field} outside a job: {line}");
        }
    }
    let job = &window[first..];
    for line in job {
        assert_eq!(line["job_id"], job_id.to_string(), "{line}");
        assert_eq!(line["kind"], "stills", "{line}");
        assert_eq!(line["attempt"], attempt, "{line}");
        assert_eq!(line["slot"], "interactive", "{line}");
        assert_eq!(line["component"], "worker", "{line}");
    }
    assert_eq!(msg(&job[job.len() - 1]), "job finished");
    job
}

#[tokio::test]
async fn job_lines_carry_the_job_fields_and_err_code_on_failure_and_lines_outside_a_job_none() {
    // Arrange: the subscriber is installed for this thread; the test runtime is single threaded, so the slot
    // loop, the lease heartbeat task and the scripted API all run here.
    let lines = Lines::default();
    let clock = Arc::new(ManualClock::new(Timestamp::from_unix_micros(
        1_793_956_272_123_456,
    )));
    let (log, stats) = subscriber(
        LogConfig {
            format: LogFormat::Json,
            level: tracing::Level::INFO,
            component: Component::Worker,
        },
        clock,
        Arc::new(lines.clone()),
    );
    let _installed = tracing::subscriber::set_default(log);
    let api = ScriptedApi::start().await;
    let done = Entry::new(1, JobKind::Stills);
    // Heartbeats every 10 ms answered 503 while the probe takes 100 ms: the heartbeat task logs during the job.
    let mut failing = Entry::new(2, JobKind::Stills)
        .lease_ms(30)
        .lease_status(503);
    failing.job.attempt = 3;
    let (done_id, failing_id) = (done.id(), failing.id());
    let hashes = [
        done.job.content_hash.to_string(),
        failing.job.content_hash.to_string(),
    ];
    api.enqueue(done);
    api.enqueue(failing);
    let mut rig = Rig::new(&api, SlotName::Interactive, WORKER);
    rig.decoder.probes([
        Answer::Probe(photo_probe()),
        Answer::OverTime {
            delay: Duration::from_millis(100),
            alive_every: None,
            answer: Box::new(Answer::Error(DecodeError::Corrupt)),
        },
    ]);
    rig.decoder
        .stills([Answer::image(1440, 1080), Answer::image(1440, 1080)]);

    // Act
    let first_end = rig.run_one().await;
    let first = lines.take();
    let second_end = rig.run_one().await;
    let second = lines.take();

    // Assert: the success, with the gate's line before it.
    assert_eq!(first_end, JobEnd::Derived);
    let first_values = parse(&first);
    let done_lines = job_lines(&first_values, done_id, 1, &["decoder slot ready"]);
    assert!(
        first_values
            .iter()
            .any(|line| msg(line) == "decoder slot ready"),
        "the gate wrote its line: {first:?}"
    );
    assert!(
        done_lines.iter().all(|line| line.get("err_code").is_none()),
        "{done_lines:?}"
    );

    // Assert: the failure, its heartbeat lines and its failure line with the code.
    assert_eq!(
        second_end,
        JobEnd::Failed(FailureReport {
            code: "Corrupt".to_owned(),
            disposition: Disposition::Permanent,
        })
    );
    let second_values = parse(&second);
    let failing_lines = job_lines(&second_values, failing_id, 3, &[]);
    assert!(
        failing_lines
            .iter()
            .any(|line| msg(line) == "lease heartbeat failed"),
        "the heartbeat task's lines are the job's: {second:?}"
    );
    let coded: Vec<&Value> = failing_lines
        .iter()
        .filter(|line| line.get("err_code").is_some())
        .collect();
    assert_eq!(coded.len(), 1, "{coded:?}");
    assert_eq!(msg(coded[0]), "job failed");
    assert_eq!(coded[0]["level"], "warn");
    assert_eq!(coded[0]["err_code"], "Corrupt");

    // Assert: nothing leaks.
    let scratch = rig.scratch_root().to_str().expect("a text path").to_owned();
    let socket = rig.socket.to_str().expect("a text path").to_owned();
    for line in first.iter().chain(&second) {
        assert!(!line.contains(&scratch), "scratch path: {line}");
        assert!(!line.contains(&socket), "socket path: {line}");
        for hash in &hashes {
            assert!(!line.contains(hash.as_str()), "content hash: {line}");
        }
    }
    assert_eq!(stats().rejected_fields, 0);
}
