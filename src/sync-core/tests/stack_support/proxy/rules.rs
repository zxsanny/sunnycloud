//! What the proxy matches and records: path matches, fault rules and one log entry per request.

use std::time::Duration;

use serde_json::{Value, json};

#[derive(Clone, Copy, Debug)]
pub enum Match {
    Exact(&'static str),
    Prefix(&'static str),
    Suffix(&'static str),
}

impl Match {
    pub(super) fn hit(self, path: &str) -> bool {
        match self {
            Match::Exact(exact) => path == exact,
            Match::Prefix(prefix) => path.starts_with(prefix),
            Match::Suffix(suffix) => path.ends_with(suffix),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Rule {
    /// The request reaches the server; its answer is replaced by a stream reset, `times` times.
    DropAnswer {
        method: &'static str,
        path: Match,
        times: u32,
    },
    /// After `after` 2xx answers on matching requests, every further matching request is reset unsent.
    RefuseAfter {
        method: &'static str,
        path: Match,
        after: usize,
    },
    /// When the response body bytes forwarded on matching paths reach `bytes`, the response that crosses the
    /// offset stops there and its TCP connection is reset.
    ResetConnectionAt { path: Match, bytes: u64 },
}

pub(super) struct Armed {
    pub(super) rule: Rule,
    pub(super) used: u32,
    pub(super) answered: usize,
    pub(super) bytes: u64,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub seq: usize,
    /// Since the proxy started; compare with [`Proxy::elapsed`].
    pub at: Duration,
    pub answered_at: Option<Duration>,
    pub connection: u64,
    pub method: String,
    pub path: String,
    /// Path and query, as the client sent them (scanned for tokens, never redacted).
    pub target: String,
    /// `none`, the label of a known token, or `unknown`.
    pub auth: String,
    pub range: Option<String>,
    pub request_bytes: usize,
    pub(super) request_text: Option<String>,
    pub status: Option<u16>,
    pub response_bytes: usize,
    pub(super) response_text: Option<String>,
    pub fault: Option<&'static str>,
}

impl Entry {
    pub fn request_json(&self) -> Value {
        self.request_text
            .as_deref()
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or(Value::Null)
    }

    pub fn response_json(&self) -> Value {
        self.response_text
            .as_deref()
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or(Value::Null)
    }

    pub fn is(&self, method: &str, path: Match) -> bool {
        self.method == method && path.hit(&self.path)
    }

    /// The length of a `bytes=start-end` range, 0 without one.
    pub fn range_len(&self) -> u64 {
        self.range
            .as_deref()
            .and_then(|range| range.strip_prefix("bytes="))
            .and_then(|spec| spec.split_once('-'))
            .and_then(|(start, end)| Some((start.parse::<u64>().ok()?, end.parse::<u64>().ok()?)))
            .map_or(0, |(start, end)| end + 1 - start)
    }

    pub(super) fn to_json(&self) -> Value {
        json!({
            "seq": self.seq,
            "at_ms": self.at.as_millis() as u64,
            "answered_ms": self.answered_at.map(|at| at.as_millis() as u64),
            "connection": self.connection,
            "method": self.method,
            "target": self.target,
            "auth": self.auth,
            "range": self.range,
            "request_bytes": self.request_bytes,
            "request": self.request_text,
            "status": self.status,
            "response_bytes": self.response_bytes,
            "response": self.response_text,
            "fault": self.fault,
        })
    }
}
