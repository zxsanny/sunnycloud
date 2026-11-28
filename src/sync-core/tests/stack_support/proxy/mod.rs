//! The suite's fault proxy (test infrastructure, AZ-3971 "the fault proxy"): an HTTP/2 server on 127.0.0.1
//! with a CA made per run, which forwards every request unchanged to Caddy (`sunnycloud.test`, HTTP/2, TLS 1.3
//! with the stack's root) and writes what passed: method, URL, the bearer's label (never the token), the
//! `Range`, sizes, JSON bodies with every known token replaced by its label, status and timing.
//!
//! Rules inject the faults the cases name: an answer dropped after the server applied the request, requests
//! refused after a count of answers, a TCP reset (zero linger) part way through a response at a byte offset.
//! The client under test is unchanged: it connects to the proxy's URL through `connect_with_roots`.

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};
use hyper::body::{Body, Incoming};
use hyper::header::{
    AUTHORIZATION, CONNECTION, CONTENT_LENGTH, CONTENT_TYPE, HOST, HeaderMap, RANGE,
    TRANSFER_ENCODING,
};
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::{TokioExecutor, TokioIo};
use rustls::pki_types::CertificateDer;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio_rustls::TlsAcceptor;

mod body;
mod rules;

pub use body::ProxyBody;
pub use rules::{Entry, Match, Rule};

use rules::Armed;

use super::case::{ACCESS_SENTINEL, REFRESH_SENTINEL};
use super::{StackEnv, edge_tls};
use crate::support::{TlsMode, generate};

const WINDOW_STREAM: u32 = 8 * 1024 * 1024;
const WINDOW_CONN: u32 = 32 * 1024 * 1024;
/// Bodies kept as text when they are JSON and at most this long.
const TEXT_LIMIT: usize = 1024 * 1024;

struct Shared {
    upstream: reqwest::Client,
    base: String,
    started: Instant,
    log: Mutex<Vec<Entry>>,
    rules: Mutex<Vec<Armed>>,
    labels: Mutex<Vec<(String, String)>>,
    next_connection: AtomicU64,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn label_of(&self, headers: &HeaderMap) -> String {
        let Some(value) = headers.get(AUTHORIZATION) else {
            return "none".to_owned();
        };
        let text = String::from_utf8_lossy(value.as_bytes());
        let token = text.strip_prefix("Bearer ").unwrap_or(&text);
        locked(&self.labels)
            .iter()
            .find(|(known, _)| known == token)
            .map_or_else(|| "unknown".to_owned(), |(_, label)| label.clone())
    }

    fn redact(&self, text: String) -> String {
        locked(&self.labels)
            .iter()
            .fold(text, |text, (token, label)| {
                text.replace(token, &format!("<{label}>"))
            })
    }

    fn text_of(&self, headers: &HeaderMap, body: &Bytes) -> Option<String> {
        let json = headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("json"));
        (json && body.len() <= TEXT_LIMIT)
            .then(|| self.redact(String::from_utf8_lossy(body).into_owned()))
    }

    fn update(&self, seq: usize, change: impl FnOnce(&mut Entry)) {
        if let Some(entry) = locked(&self.log).get_mut(seq) {
            change(entry);
        }
    }

    fn refused(&self, method: &str, path: &str) -> bool {
        locked(&self.rules).iter().any(|armed| match armed.rule {
            Rule::RefuseAfter {
                method: m,
                path: p,
                after,
            } => m == method && p.hit(path) && armed.answered >= after,
            _ => false,
        })
    }

    /// Applies the rules to a forwarded answer: `Err` drops it, `Ok(Some(n))` stops it after `n` bytes.
    fn after_answer(
        &self,
        method: &str,
        path: &str,
        status: u16,
        len: usize,
    ) -> Result<Option<usize>, ()> {
        let mut rules = locked(&self.rules);
        let mut stop = None;
        for armed in rules.iter_mut() {
            match armed.rule {
                Rule::RefuseAfter {
                    method: m, path: p, ..
                } => {
                    if m == method && p.hit(path) && (200..300).contains(&status) {
                        armed.answered += 1;
                    }
                }
                Rule::DropAnswer {
                    method: m,
                    path: p,
                    times,
                } => {
                    if m == method && p.hit(path) && armed.used < times {
                        armed.used += 1;
                        return Err(());
                    }
                }
                Rule::ResetConnectionAt { path: p, bytes } => {
                    if p.hit(path) && armed.used == 0 {
                        let len = len as u64;
                        if armed.bytes + len >= bytes {
                            armed.used = 1;
                            stop = Some(usize::try_from(bytes - armed.bytes).unwrap_or(0));
                        }
                        armed.bytes += len;
                    }
                }
            }
        }
        Ok(stop)
    }
}

pub struct Proxy {
    shared: Arc<Shared>,
    addr: SocketAddr,
    ca: CertificateDer<'static>,
    task: tokio::task::JoinHandle<()>,
    log_file: Mutex<Option<PathBuf>>,
}

impl Proxy {
    pub async fn start(env: &StackEnv) -> Self {
        let upstream = reqwest::Client::builder()
            .tls_backend_preconfigured(edge_tls(&env.root_ca, &[b"h2"]))
            .http2_prior_knowledge()
            .http2_initial_stream_window_size(WINDOW_STREAM)
            .http2_initial_connection_window_size(WINDOW_CONN)
            .http2_adaptive_window(false)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(120))
            .build()
            .expect("upstream HTTP/2 client");
        let shared = Arc::new(Shared {
            upstream,
            base: env.base_url.clone(),
            started: Instant::now(),
            log: Mutex::new(Vec::new()),
            rules: Mutex::new(Vec::new()),
            labels: Mutex::new(vec![
                (ACCESS_SENTINEL.to_owned(), "sentinel-access".to_owned()),
                (REFRESH_SENTINEL.to_owned(), "sentinel-refresh".to_owned()),
            ]),
            next_connection: AtomicU64::new(0),
        });
        let pki = generate(TlsMode::Tls13H2);
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("proxy listener");
        let addr = listener.local_addr().expect("proxy address");
        let acceptor = TlsAcceptor::from(pki.server_config);
        let task = tokio::spawn(accept_loop(listener, acceptor, Arc::clone(&shared)));
        Self {
            shared,
            addr,
            ca: pki.ca,
            task,
            log_file: Mutex::new(None),
        }
    }

    pub fn url(&self) -> String {
        format!("https://127.0.0.1:{}", self.addr.port())
    }

    pub fn ca(&self) -> CertificateDer<'static> {
        self.ca.clone()
    }

    /// A token the log names by `label`, in `Authorization` and in bodies.
    pub fn label(&self, token: &str, label: &str) {
        locked(&self.shared.labels).push((token.to_owned(), label.to_owned()));
    }

    pub fn arm(&self, rule: Rule) {
        locked(&self.shared.rules).push(Armed {
            rule,
            used: 0,
            answered: 0,
            bytes: 0,
        });
    }

    pub fn disarm(&self) {
        locked(&self.shared.rules).clear();
    }

    pub fn entries(&self) -> Vec<Entry> {
        locked(&self.shared.log).clone()
    }

    pub fn len(&self) -> usize {
        locked(&self.shared.log).len()
    }

    pub fn elapsed(&self) -> Duration {
        self.shared.started.elapsed()
    }

    /// The instant of an entry's arrival.
    pub fn instant_of(&self, entry: &Entry) -> Instant {
        self.shared.started + entry.at
    }

    /// Every entry as its JSON line (URLs raw, bodies with known tokens replaced by labels), for the token scan.
    pub fn log_text(&self) -> String {
        locked(&self.shared.log)
            .iter()
            .map(|entry| entry.to_json().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Where the log goes when the proxy is dropped, also when the case failed.
    pub fn log_to(&self, path: PathBuf) {
        *locked(&self.log_file) = Some(path);
    }

    pub fn write_log(&self, path: &Path) {
        let lines: Vec<String> = locked(&self.shared.log)
            .iter()
            .map(|entry| entry.to_json().to_string())
            .collect();
        std::fs::write(path, lines.join("\n") + "\n")
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
        if let Some(path) = locked(&self.log_file).take() {
            self.write_log(&path);
        }
    }
}

async fn accept_loop(listener: TcpListener, acceptor: TlsAcceptor, shared: Arc<Shared>) {
    let mut connections = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((tcp, _)) => {
                    connections.spawn(serve(tcp, acceptor.clone(), Arc::clone(&shared)));
                }
                Err(error) => tracing::warn!(%error, "proxy accept failed"),
            },
            Some(_) = connections.join_next() => {}
        }
    }
}

async fn serve(tcp: TcpStream, acceptor: TlsAcceptor, shared: Arc<Shared>) {
    // Zero linger: closing the socket on an abort sends a TCP reset, as `shape-flaky` does.
    if let Err(error) = tcp.set_zero_linger() {
        tracing::warn!(%error, "proxy could not set zero linger");
    }
    let tls = match acceptor.accept(tcp).await {
        Ok(tls) => tls,
        Err(error) => {
            tracing::warn!(%error, "proxy handshake failed");
            return;
        }
    };
    let connection = shared.next_connection.fetch_add(1, Ordering::Relaxed);
    let (abort_tx, mut abort_rx) = watch::channel(false);
    let abort = Arc::new(abort_tx);
    let service = service_fn(move |request| {
        handle(Arc::clone(&shared), connection, Arc::clone(&abort), request)
    });
    let serving = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
        .initial_stream_window_size(WINDOW_STREAM)
        .initial_connection_window_size(WINDOW_CONN)
        .max_concurrent_streams(256)
        .serve_connection(TokioIo::new(tls), service);
    tokio::select! {
        result = serving => if let Err(error) = result {
            tracing::debug!(%error, "proxy connection ended");
        },
        _ = abort_rx.wait_for(|aborted| *aborted) => {
            tracing::info!(connection, "proxy reset a client connection");
        }
    }
}

async fn read_body(mut body: Incoming) -> Result<Bytes, String> {
    let mut data = BytesMut::new();
    while !body.is_end_stream() {
        match std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await {
            Some(Ok(frame)) => {
                if let Ok(chunk) = frame.into_data() {
                    data.extend_from_slice(&chunk);
                }
            }
            Some(Err(error)) => return Err(error.to_string()),
            None => break,
        }
    }
    Ok(data.freeze())
}

pub(super) fn reset(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, why)
}

fn hop_by_hop(headers: &mut HeaderMap) {
    for name in [HOST, CONTENT_LENGTH, CONNECTION, TRANSFER_ENCODING] {
        headers.remove(name);
    }
    headers.remove("keep-alive");
}

async fn handle(
    shared: Arc<Shared>,
    connection: u64,
    abort: Arc<watch::Sender<bool>>,
    request: Request<Incoming>,
) -> Result<Response<ProxyBody>, io::Error> {
    let (parts, incoming) = request.into_parts();
    let method = parts.method.to_string();
    let path = parts.uri.path().to_owned();
    let target = parts
        .uri
        .path_and_query()
        .map_or_else(|| path.clone(), ToString::to_string);
    let seq = {
        let mut log = locked(&shared.log);
        let seq = log.len();
        log.push(Entry {
            seq,
            at: shared.started.elapsed(),
            answered_at: None,
            connection,
            method: method.clone(),
            path: path.clone(),
            target: target.clone(),
            auth: shared.label_of(&parts.headers),
            range: parts
                .headers
                .get(RANGE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
            request_bytes: 0,
            request_text: None,
            status: None,
            response_bytes: 0,
            response_text: None,
            fault: None,
        });
        seq
    };
    let body = match read_body(incoming).await {
        Ok(body) => body,
        Err(error) => {
            tracing::debug!(%error, "proxy: request body incomplete");
            shared.update(seq, |entry| entry.fault = Some("request body incomplete"));
            return Err(reset("request body incomplete"));
        }
    };
    let request_text = shared.text_of(&parts.headers, &body);
    shared.update(seq, |entry| {
        entry.request_bytes = body.len();
        entry.request_text = request_text;
    });
    if shared.refused(&method, &path) {
        shared.update(seq, |entry| entry.fault = Some("refused"));
        return Err(reset("refused by rule"));
    }

    let mut headers = parts.headers.clone();
    hop_by_hop(&mut headers);
    let forwarded = shared
        .upstream
        .request(parts.method.clone(), format!("{}{target}", shared.base))
        .headers(headers)
        .body(body)
        .send()
        .await;
    let answer = match forwarded {
        Ok(answer) => answer,
        Err(error) => {
            tracing::warn!(error = %error.without_url(), "proxy: upstream request failed");
            shared.update(seq, |entry| entry.fault = Some("upstream failed"));
            return Err(reset("upstream failed"));
        }
    };
    let status = answer.status().as_u16();
    let mut answer_headers = answer.headers().clone();
    let data = match answer.bytes().await {
        Ok(data) => data,
        Err(error) => {
            tracing::warn!(error = %error.without_url(), "proxy: upstream body failed");
            shared.update(seq, |entry| entry.fault = Some("upstream body failed"));
            return Err(reset("upstream body failed"));
        }
    };
    let response_text = shared.text_of(&answer_headers, &data);
    let answered_at = shared.started.elapsed();
    shared.update(seq, |entry| {
        entry.status = Some(status);
        entry.response_bytes = data.len();
        entry.response_text = response_text;
        entry.answered_at = Some(answered_at);
    });
    let stop = match shared.after_answer(&method, &path, status, data.len()) {
        Ok(stop) => stop,
        Err(()) => {
            shared.update(seq, |entry| entry.fault = Some("answer dropped"));
            return Err(reset("answer dropped by rule"));
        }
    };
    if stop.is_some() {
        shared.update(seq, |entry| entry.fault = Some("connection reset"));
    }
    hop_by_hop(&mut answer_headers);
    let mut response = Response::new(ProxyBody::new(data, stop, abort));
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
    *response.headers_mut() = answer_headers;
    Ok(response)
}
