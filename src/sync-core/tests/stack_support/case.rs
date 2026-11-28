//! One case of the suite: its report row, its NOT-RUN legs, its measurements, its DEBUG log and the token
//! scan of ST-13-2 over what it wrote. Each case runs in its own process (the driver runs them one by one), so
//! the `tracing` subscriber and the panic hook are global to the case.
//!
//! Files in `e2e-results/sync-core/` (never committed): `report.csv` and `not-run.csv` in the harness's columns,
//! `measurements.jsonl`, `<case>.log` (every `tracing` event of the client, DEBUG and up), `<case>-proxy.jsonl`.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use serde_json::{Value, json};
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, registry};

use super::StackEnv;

pub const ACCESS_SENTINEL: &str = "ACC-SENTINEL";
pub const REFRESH_SENTINEL: &str = "REF-SENTINEL";
const REPORT_HEADER: &str = "Test ID,Test Name,Execution Time (ms),Result,Error Message";
const NOT_RUN_HEADER: &str = "Test ID,Code,Reason";

static PANIC: Mutex<Option<String>> = Mutex::new(None);
static LOG: OnceLock<Mutex<File>> = OnceLock::new();

struct FileLog;

struct Fields<'a>(&'a mut String);

impl Visit for Fields<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        // Writing to a String cannot fail.
        write!(self.0, " {}={:?}", field.name(), value).expect("write to String");
    }
}

impl<S: Subscriber> Layer<S> for FileLog {
    /// DEBUG and up, every target (the client, the runtime and the proxy of the same process).
    /// The HTTP/2 codec's own DEBUG lines (one per frame, no header value) are left out: a 5 GiB transfer
    /// would write a gigabyte of them.
    fn enabled(&self, metadata: &tracing::Metadata<'_>, _ctx: Context<'_, S>) -> bool {
        let limit = if metadata.target().starts_with("h2::") {
            tracing::Level::INFO
        } else {
            tracing::Level::DEBUG
        };
        *metadata.level() <= limit
    }

    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let mut line = format!("{} {}", meta.level(), meta.target());
        event.record(&mut Fields(&mut line));
        write_line(&line);
    }
}

fn write_line(line: &str) {
    if let Some(file) = LOG.get() {
        let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = writeln!(file, "{line}") {
            eprintln!("case log write failed: {error}");
        }
    }
}

/// `log`-crate records (reqwest, rustls-platform-verifier) into the same file, DEBUG and up, marked `[log]`; the
/// core itself logs through `tracing` only.
struct LogRecords;

static LOG_RECORDS: LogRecords = LogRecords;

impl log::Log for LogRecords {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Debug
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            write_line(&format!(
                "{} {} [log] message={}",
                record.level(),
                record.target(),
                record.args()
            ));
        }
    }

    fn flush(&self) {}
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

fn append(path: &Path, header: &str, row: &str) -> io::Result<()> {
    let fresh = !path.exists();
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    if fresh {
        writeln!(file, "{header}")?;
    }
    writeln!(file, "{row}")
}

pub struct Case {
    pub id: &'static str,
    pub name: &'static str,
    dir: PathBuf,
    started: Instant,
    secrets: Mutex<Vec<String>>,
    texts: Mutex<Vec<String>>,
    finished: Mutex<bool>,
}

impl Case {
    /// Opens the case: its log file, the global subscriber and the panic hook that keeps the message for the
    /// FAIL row.
    pub fn start(env: &StackEnv, id: &'static str, name: &'static str) -> Self {
        let dir = env.suite_dir();
        std::fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display()));
        let log_path = dir.join(format!("{name}.log"));
        let file = File::create(&log_path)
            .unwrap_or_else(|error| panic!("{}: {error}", log_path.display()));
        if LOG.set(Mutex::new(file)).is_err() {
            panic!("a case runs in its own process; its log was already open");
        }
        if let Err(error) = tracing::subscriber::set_global_default(registry().with(FileLog)) {
            panic!("a case runs in its own process; the subscriber was already set: {error}");
        }
        if let Err(error) = log::set_logger(&LOG_RECORDS) {
            panic!("a case runs in its own process; the log-crate logger was already set: {error}");
        }
        log::set_max_level(log::LevelFilter::Debug);
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            *PANIC.lock().unwrap_or_else(PoisonError::into_inner) = Some(info.to_string());
            default_hook(info);
        }));
        tracing::info!(case = id, name, "case started");
        Self {
            id,
            name,
            dir,
            started: Instant::now(),
            secrets: Mutex::new(Vec::new()),
            texts: Mutex::new(Vec::new()),
            finished: Mutex::new(false),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A real token of this case: the scan at the end counts it like the sentinels.
    pub fn watch_secret(&self, value: &str) {
        self.secrets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(value.to_owned());
    }

    /// Keeps the `Display` and `Debug` text of an error for the scan, and logs it.
    pub fn note_error(&self, what: &str, error: &(impl std::fmt::Display + std::fmt::Debug)) {
        let text = format!("{what}: {error} / {error:?}");
        tracing::debug!(what, error = %error, "error seen by the case");
        self.texts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(text);
    }

    /// Text the scan reads besides the log: request URLs, the proxy log, error texts kept elsewhere.
    pub fn note_text(&self, text: String) {
        self.texts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(text);
    }

    pub fn measure(&self, name: &str, value: Value) {
        self.write_measurement(name, value)
            .unwrap_or_else(|error| panic!("measurements.jsonl: {error}"));
    }

    fn write_measurement(&self, name: &str, value: Value) -> io::Result<()> {
        println!("[{}] measured {name} = {value}", self.id);
        let row = json!({"case": self.id, "test": self.name, "name": name, "value": value});
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("measurements.jsonl"))?;
        writeln!(file, "{row}")
    }

    /// A leg this host cannot run: a `not-run.csv` row, never a pass.
    pub fn not_run(&self, leg: &str, code: &str, reason: &str) {
        println!("[{leg}] NOT-RUN({code}): {reason}");
        let row = format!(
            "{},{},{}",
            csv_field(leg),
            csv_field(code),
            csv_field(reason)
        );
        append(&self.dir.join("not-run.csv"), NOT_RUN_HEADER, &row)
            .unwrap_or_else(|error| panic!("not-run.csv: {error}"));
    }

    /// Occurrences of the sentinels and the watched tokens in the case log, in the case's own output
    /// (`<case>.out`, which the driver writes while the case runs; absent outside the driver) and in the kept
    /// texts (error texts, the proxy's log).
    fn scan(&self) -> io::Result<usize> {
        if let Some(file) = LOG.get() {
            file.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .flush()?;
        }
        let texts = self
            .texts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .join("\n");
        let secrets = self.secrets.lock().unwrap_or_else(PoisonError::into_inner);
        let mut needles: Vec<&str> = vec![ACCESS_SENTINEL, REFRESH_SENTINEL];
        needles.extend(secrets.iter().map(String::as_str).filter(|s| !s.is_empty()));
        let count = |text: &str| -> usize {
            needles
                .iter()
                .map(|needle| text.matches(needle).count())
                .sum()
        };
        let mut found = count(&texts);
        let log = self.dir.join(format!("{}.log", self.name));
        let out = self.dir.join(format!("{}.out", self.name));
        for path in [Some(log), out.exists().then_some(out)]
            .into_iter()
            .flatten()
        {
            for line in BufReader::new(File::open(&path)?).split(b'\n') {
                found += count(&String::from_utf8_lossy(&line?));
            }
        }
        Ok(found)
    }

    fn row(&self, result: &str, message: &str) -> io::Result<()> {
        let elapsed = self.started.elapsed().as_millis();
        let row = format!(
            "{},{},{elapsed},{result},{}",
            csv_field(self.id),
            csv_field(self.name),
            csv_field(message)
        );
        *self.finished.lock().unwrap_or_else(PoisonError::into_inner) = true;
        append(&self.dir.join("report.csv"), REPORT_HEADER, &row)
    }

    /// The scan finds no token, then the PASS row.
    pub fn pass(&self) {
        self.pass_with("");
    }

    /// `pass` with a note in the row; the legs this host cannot run are `not_run` rows of their own.
    pub fn pass_with(&self, note: &str) {
        let leaks = self.scan().expect("the token scan reads the case's files");
        self.measure("token_occurrences", Value::from(leaks));
        assert_eq!(
            leaks, 0,
            "a sentinel or a real token reached the log, an error text or a URL"
        );
        self.row("PASS", note)
            .unwrap_or_else(|error| panic!("report.csv: {error}"));
    }
}

/// A case that ended without its row failed: its token scan still runs and is recorded, and the FAIL row
/// carries the panic message. Nothing here panics (it runs while the test unwinds).
impl Drop for Case {
    fn drop(&mut self) {
        let finished = *self.finished.lock().unwrap_or_else(PoisonError::into_inner);
        if finished {
            return;
        }
        let message = PANIC
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .unwrap_or_else(|| "the case ended without a result".to_owned());
        let scanned = match self.scan() {
            Ok(leaks) => match self.write_measurement("token_occurrences", Value::from(leaks)) {
                Ok(()) => format!("token occurrences: {leaks}"),
                Err(error) => format!("token occurrences: {leaks}, not recorded: {error}"),
            },
            Err(error) => format!("token scan failed: {error}"),
        };
        if let Err(error) = self.row("FAIL", &format!("{message} ({scanned})")) {
            eprintln!(
                "report.csv: the FAIL row of {} was not written: {error}",
                self.name
            );
        }
    }
}
