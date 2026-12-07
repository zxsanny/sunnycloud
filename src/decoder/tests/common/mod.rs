#![allow(dead_code)]

mod generated;
pub mod media;
pub mod reference;
pub mod video_assert;
pub mod video_measure;
pub mod video_ref;

use std::io::Read;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use decoder_runner::{
    Ceilings, Exit, Heartbeat, Job, JobContext, JobHandler, JobLimits, RunnerConfig, RunnerError,
    Watchdog, serve,
};
use media_shared::decoder_protocol::{
    Capabilities, Event, FrameReader, ImageResult, Limits, Message, Polled, Reply, Request,
    Response, SelfCheckReport, write_message,
};
use tempfile::TempDir;

pub const MIB: u64 = 1 << 20;

/// A job that runs for a set time, emits evenly spaced progress lines and records what it saw.
pub struct Scripted {
    pub run_for: Duration,
    pub progress_lines: u64,
    pub ignore_cancel: bool,
    pub panics: bool,
    pub jobs: Mutex<Vec<Job>>,
    /// The bytes of `in/source` as each job read them through `JobContext::input`.
    pub inputs: Mutex<Vec<Vec<u8>>>,
    pub cancels: AtomicUsize,
    pub running: AtomicUsize,
}

impl Scripted {
    pub fn new(run_for: Duration) -> Self {
        Self {
            run_for,
            progress_lines: 0,
            ignore_cancel: false,
            panics: false,
            jobs: Mutex::new(Vec::new()),
            inputs: Mutex::new(Vec::new()),
            cancels: AtomicUsize::new(0),
            running: AtomicUsize::new(0),
        }
    }

    pub fn lines(mut self, count: u64) -> Self {
        self.progress_lines = count;
        self
    }

    pub fn ignoring_cancel(mut self) -> Self {
        self.ignore_cancel = true;
        self
    }

    pub fn panicking(mut self) -> Self {
        self.panics = true;
        self
    }

    pub fn cancels(&self) -> usize {
        self.cancels.load(Ordering::SeqCst)
    }

    pub fn last_job(&self) -> Job {
        self.jobs
            .lock()
            .expect("jobs")
            .last()
            .expect("a job ran")
            .clone()
    }
}

impl JobHandler for Scripted {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            protocol: 2,
            vips: "v".into(),
            ffmpeg: "f".into(),
            libheif: "h".into(),
            build_timestamp: 1,
            nvenc_probe_ok: false,
            nvenc_sessions: 0,
        }
    }

    fn self_check(&self, _forbidden_targets: &[String]) -> SelfCheckReport {
        SelfCheckReport(Vec::new())
    }

    fn run(&self, job: &Job, context: &JobContext) -> Response {
        assert!(!self.panics, "scripted job panic");
        self.jobs.lock().expect("jobs").push(job.clone());
        let mut input = Vec::new();
        context
            .input()
            .read_to_end(&mut input)
            .expect("read the verified input");
        self.inputs.lock().expect("inputs").push(input);
        self.running.fetch_add(1, Ordering::SeqCst);
        let started = Instant::now();
        let mut emitted = 0;
        let cancelled = loop {
            if !self.ignore_cancel && context.is_cancelled() {
                self.cancels.fetch_add(1, Ordering::SeqCst);
                break true;
            }
            let elapsed = started.elapsed();
            if elapsed >= self.run_for {
                break false;
            }
            let due = (self.progress_lines + 1) * elapsed.as_millis() as u64
                / (self.run_for.as_millis() as u64).max(1);
            while emitted < due.min(self.progress_lines) {
                emitted += 1;
                context.progress(emitted * 1000, 1.5);
            }
            thread::sleep(Duration::from_millis(5));
        };
        self.running.fetch_sub(1, Ordering::SeqCst);
        if cancelled {
            Response::Cancelled
        } else {
            Response::ImageResult(ImageResult {
                width: 1,
                height: 1,
                bytes: 1,
            })
        }
    }
}

pub fn ceilings() -> Ceilings {
    Ceilings {
        photo: JobLimits {
            cpu: 2,
            memory_bytes: 128 * MIB,
            wall: Duration::from_secs(3),
            stall_timeout: Duration::from_secs(30),
            max_output_bytes: 32 * MIB,
        },
        video: JobLimits {
            cpu: 4,
            memory_bytes: 4096 * MIB,
            wall: Duration::from_secs(2400),
            stall_timeout: Duration::from_secs(90),
            max_output_bytes: 10 * 1024 * MIB,
        },
    }
}

pub const CONTROL_BYTES: &[u8] = b"control input";

/// `<root>/<name>/in/source` holding `content`; returns the job directory.
pub fn make_job(root: &Path, name: &str, content: &[u8]) -> PathBuf {
    let job = root.join(name);
    std::fs::create_dir_all(job.join("in")).expect("create in/");
    std::fs::write(job.join("in/source"), content).expect("write in/source");
    job
}

pub fn config(path: PathBuf, scratch_root: PathBuf, alive_interval: Duration) -> RunnerConfig {
    RunnerConfig {
        socket_path: path,
        socket_gid: None,
        scratch_root,
        alive_interval,
        watchdog: Duration::from_secs(30),
        write_timeout: Duration::from_secs(5),
        cancel_wait: Duration::from_secs(4),
        ceilings: ceilings(),
        memory_poll_interval: Duration::from_millis(100),
        photo_max_pixels: 250_000_000,
        nvenc: false,
    }
}

pub fn greedy_limits() -> Limits {
    Limits {
        cpu: 64,
        memory_bytes: 64 * 1024 * 1024 * MIB,
        wall: 3_600_000,
        stall_timeout: 3_600_000,
        max_output_bytes: 1 << 40,
    }
}

pub fn render_still_in(job_dir: &Path) -> Request {
    Request::RenderStill {
        job_dir: job_dir.to_str().expect("utf8 path").into(),
        max_edge: 320,
        poster_at_ms: None,
        params_version: 1,
        limits: greedy_limits(),
    }
}

pub fn hello() -> Request {
    Request::Hello { protocol: 2 }
}

pub struct Fixture {
    pub handler: Arc<Scripted>,
    pub path: PathBuf,
    /// The scratch root of this runner; it holds the valid job `job` made at start.
    pub scratch: PathBuf,
    stop: Arc<AtomicBool>,
    _watchdog: Watchdog,
    thread: Option<JoinHandle<Result<Exit, RunnerError>>>,
    _dir: TempDir,
}

impl Fixture {
    pub fn start(handler: Scripted, alive_interval: Duration) -> Self {
        Self::start_with(handler, alive_interval, |_| {})
    }

    pub fn start_with(
        handler: Scripted,
        alive_interval: Duration,
        edit: impl FnOnce(&mut RunnerConfig),
    ) -> Self {
        let handler = Arc::new(handler);
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("decoder.sock");
        let scratch = dir.path().join("scratch");
        make_job(&scratch, "job", CONTROL_BYTES);
        let mut config = config(path.clone(), scratch.clone(), alive_interval);
        edit(&mut config);
        let listener = decoder_runner::socket::bind(&path, None).expect("bind");
        let stop = Arc::new(AtomicBool::new(false));
        let heartbeat = Arc::new(Heartbeat::new());
        let watchdog =
            Watchdog::spawn(Arc::clone(&heartbeat), config.watchdog).expect("spawn watchdog");
        let thread = {
            let (handler, stop) = (Arc::clone(&handler), Arc::clone(&stop));
            thread::spawn(move || serve_on(&listener, &handler, &config, &stop, &heartbeat))
        };
        Self {
            handler,
            path,
            scratch,
            stop,
            _watchdog: watchdog,
            thread: Some(thread),
            _dir: dir,
        }
    }

    pub fn job_dir(&self) -> PathBuf {
        self.scratch.join("job")
    }

    pub fn render_still(&self) -> Request {
        render_still_in(&self.job_dir())
    }

    pub fn connect(&self) -> Client {
        Client::new(UnixStream::connect(&self.path).expect("connect"))
    }

    /// Waits for `serve` to return by itself (violation or fatal error).
    pub fn outcome(mut self) -> Result<Exit, RunnerError> {
        let thread = self.thread.take().expect("serve thread");
        let deadline = Instant::now() + Duration::from_secs(5);
        while !thread.is_finished() {
            assert!(Instant::now() < deadline, "serve did not return in 5 s");
            thread::sleep(Duration::from_millis(10));
        }
        thread.join().expect("serve thread panicked")
    }
}

fn serve_on(
    listener: &UnixListener,
    handler: &Arc<Scripted>,
    config: &RunnerConfig,
    stop: &AtomicBool,
    heartbeat: &Heartbeat,
) -> Result<Exit, RunnerError> {
    serve(listener, handler, config, stop, heartbeat)
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

// A short-lived value matched at once in the tests: boxing would only add noise.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum Received {
    Reply(Reply),
    Silence,
    Closed,
}

pub struct Client {
    pub stream: UnixStream,
    reader: FrameReader,
}

impl Client {
    pub fn new(stream: UnixStream) -> Self {
        stream
            .set_read_timeout(Some(Duration::from_millis(20)))
            .expect("read timeout");
        Self {
            stream,
            reader: FrameReader::new(),
        }
    }

    pub fn send(&mut self, request: Request) {
        write_message(&mut self.stream, &Message::Request(request)).expect("send request");
    }

    pub fn send_raw(&mut self, bytes: &[u8]) {
        use std::io::Write;
        self.stream.write_all(bytes).expect("send raw");
    }

    pub fn send_payload(&mut self, payload: &[u8]) {
        let mut frame = (payload.len() as u32).to_be_bytes().to_vec();
        frame.extend_from_slice(payload);
        self.send_raw(&frame);
    }

    /// The next reply, or why there is none within `within`.
    pub fn recv(&mut self, within: Duration) -> Received {
        let deadline = Instant::now() + within;
        loop {
            match self.reader.poll_reply(&mut self.stream) {
                Ok(Polled::Ready(reply)) => return Received::Reply(reply),
                Ok(Polled::Closed) => return Received::Closed,
                Ok(Polled::Pending) => {}
                Err(decoder_error) => {
                    // A reset after unread data counts as the runner closing the connection.
                    if matches!(
                        &decoder_error,
                        media_shared::decoder_protocol::ReadError::Io(_)
                    ) {
                        return Received::Closed;
                    }
                    panic!("runner sent an invalid frame: {decoder_error}");
                }
            }
            if Instant::now() >= deadline {
                return Received::Silence;
            }
        }
    }

    /// The response to the request in flight. The protocol lets the runner send `Alive` while a job request is in
    /// flight (decoder_protocol.md, Messages: Events), so a job that outlasts the alive interval on a loaded host
    /// answers after one; `Alive` is skipped. Any other event still fails here.
    pub fn expect_response(&mut self, within: Duration) -> Response {
        let deadline = Instant::now() + within;
        loop {
            match self.recv(deadline.saturating_duration_since(Instant::now())) {
                Received::Reply(Reply::Response(response)) => return response,
                Received::Reply(Reply::Event(Event::Alive)) => {}
                other => panic!("expected a response, got {other:?}"),
            }
        }
    }

    /// The response to a job request (probe, render, transcode). The runner sends `Alive` and `Progress` events while
    /// a job runs, so a job that outlasts the alive interval on a loaded host answers after one; they are skipped.
    pub fn expect_job_response(&mut self, within: Duration) -> Response {
        let deadline = Instant::now() + within;
        loop {
            match self.recv(deadline.saturating_duration_since(Instant::now())) {
                Received::Reply(Reply::Response(response)) => return response,
                Received::Reply(Reply::Event(_)) => {}
                other => panic!("expected a job response, got {other:?}"),
            }
        }
    }
}
