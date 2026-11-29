//! The typed field API. Each function accepts exactly one type and hands `tracing` a value the formatter
//! accepts; the logging macros call the function named like the field, so a field outside the schema is a
//! compile error.

use std::error::Error;

use sc_error::CorrelationId;
use tracing::Value;
use tracing::field::display;
use uuid::Uuid;

pub fn request_id(id: CorrelationId) -> impl Value {
    display(id)
}

pub fn account_id(id: Uuid) -> impl Value {
    display(id.hyphenated())
}

pub fn node_id(id: Uuid) -> impl Value {
    display(id.hyphenated())
}

/// The id of a media job (the worker job a decoder serves).
pub fn job_id(id: Uuid) -> impl Value {
    display(id.hyphenated())
}

/// The kind of a media job (`stills`, `poster`, `transcode`): the name of an enumeration value.
pub fn kind(name: &'static str) -> &'static str {
    name
}

/// The attempt number of a job's claim (the API counts them).
pub fn attempt(attempt: u32) -> u32 {
    attempt
}

/// The worker slot serving a job (`interactive`, `general`).
pub fn slot(name: &'static str) -> &'static str {
    name
}

/// The failure code of a job (`Corrupt`, `input_too_large`): the error class, never a message or a path.
pub fn err_code(code: &'static str) -> &'static str {
    code
}

/// A route template (`/api/v1/nodes/{id}`), never the request path.
pub fn route(template: &'static str) -> &'static str {
    template
}

pub fn status(status: u16) -> u16 {
    status
}

pub fn duration_ms(milliseconds: u64) -> u64 {
    milliseconds
}

/// The error and its causes.
pub fn err<'a>(error: &'a (dyn Error + 'static)) -> &'a (dyn Error + 'static) {
    error
}
