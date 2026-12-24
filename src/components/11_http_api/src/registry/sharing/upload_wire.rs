//! The JSON of a visitor's uploads (ADR-027). A request names no folder and no existing file, and an answer holds no id,
//! no name and no content of the folder.

use contracts::{
    CommitLinkBatch, CommitLinkUpload, EntryError, LinkBatchEntry, LinkUploadOutcome,
    StartLinkUpload, StartUploadOutcome,
};
use serde_json::{Value, json};

use crate::json_body::{self, optional, required, text, timestamp, uuid};
use crate::port_error::entry_error_code;
use crate::registry::SchemaRef;
use crate::registry::transfer::wire;

/// `{name, declared_size, client_key}`. The key is a random UUID: the visitors of a link share it as one sender, so a
/// key that can be guessed would open the upload of another visitor.
pub(super) fn start(body: &Value) -> Option<StartLinkUpload> {
    let members = json_body::object(body, &["name", "declared_size", "client_key"])?;
    Some(StartLinkUpload {
        name: required(members, "name", text)?,
        declared_size: required(members, "declared_size", wire::size)?,
        client_key: required(members, "client_key", uuid)?.to_string(),
    })
}

/// `{upload_id, name, blocklist: [64 hex], client_mtime?}`.
pub(super) fn commit(body: &Value) -> Option<CommitLinkUpload> {
    let members = json_body::object(body, &["upload_id", "name", "blocklist", "client_mtime"])?;
    Some(CommitLinkUpload {
        upload_id: required(members, "upload_id", uuid)?,
        name: required(members, "name", text)?,
        blocklist: required(members, "blocklist", wire::blocklist)?,
        client_mtime: optional(members, "client_mtime", timestamp)?,
    })
}

/// `{commit_id, entries: [{staged_key, name, client_mtime?}]}`.
pub(super) fn batch(body: &Value) -> Option<CommitLinkBatch> {
    let members = json_body::object(body, &["commit_id", "entries"])?;
    Some(CommitLinkBatch {
        commit_id: required(members, "commit_id", uuid)?,
        entries: required(members, "entries", |list| {
            list.as_array()?.iter().map(batch_entry).collect()
        })?,
    })
}

fn batch_entry(entry: &Value) -> Option<LinkBatchEntry> {
    let members = json_body::object(entry, &["staged_key", "name", "client_mtime"])?;
    Some(LinkBatchEntry {
        staged_key: required(members, "staged_key", uuid)?,
        name: required(members, "name", text)?,
        client_mtime: optional(members, "client_mtime", timestamp)?,
    })
}

pub(super) fn outcome(outcome: LinkUploadOutcome) -> Value {
    match outcome {
        LinkUploadOutcome::Started(started) => {
            wire::start_outcome(&StartUploadOutcome::Started(started))
        }
        LinkUploadOutcome::Received => json!({"outcome": "received"}),
    }
}

pub(super) fn received() -> Value {
    json!({"outcome": "received"})
}

pub(super) fn batch_result(entries: &[Result<(), EntryError>]) -> Value {
    let entries: Vec<Value> = entries
        .iter()
        .map(|entry| match entry {
            Ok(()) => json!({"status": "received"}),
            Err(error) => {
                json!({"status": "entry_error", "code": entry_error_code(error).as_str()})
            }
        })
        .collect();
    json!({"entries": entries})
}

const UUID: fn() -> Value = || json!({"type": "string", "format": "uuid"});
const NAME: fn() -> Value = || json!({"type": "string"});
const TIME: fn() -> Value = || json!({"type": "string", "format": "date-time"});

pub(super) const START_REQUEST: SchemaRef = SchemaRef {
    name: "StartLinkUploadRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["name", "declared_size", "client_key"],
            "additionalProperties": false,
            "properties": {
                "name": NAME(),
                "declared_size": {"type": "integer", "minimum": 0},
                "client_key": {"type": "string", "format": "uuid", "description": "Random; the same key resumes the same upload."}
            }
        })
    },
};

pub(super) const START_RESPONSE: SchemaRef = SchemaRef {
    name: "LinkUploadOutcome",
    build: || {
        json!({
            "type": "object",
            "required": ["outcome"],
            "properties": {
                "outcome": {"type": "string", "enum": ["session", "received"]},
                "upload_id": UUID(),
                "need_blocks": {"type": "array", "items": {"type": "integer", "minimum": 0}},
                "block_size": {"type": "integer"},
                "lane_limit": {"type": "integer"},
                "expires_at": TIME()
            }
        })
    },
};

pub(super) const COMMIT_REQUEST: SchemaRef = SchemaRef {
    name: "CommitLinkUploadRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["upload_id", "name", "blocklist"],
            "additionalProperties": false,
            "properties": {
                "upload_id": UUID(),
                "name": NAME(),
                "blocklist": {"type": "array", "items": {"type": "string", "description": "64 hex digits."}},
                "client_mtime": TIME()
            }
        })
    },
};

pub(super) const RECEIVED: SchemaRef = SchemaRef {
    name: "LinkUploadReceived",
    build: || {
        json!({
            "type": "object",
            "required": ["outcome"],
            "properties": {"outcome": {"type": "string", "enum": ["received"]}}
        })
    },
};

pub(super) const BATCH_REQUEST: SchemaRef = SchemaRef {
    name: "CommitLinkBatchRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["commit_id", "entries"],
            "additionalProperties": false,
            "properties": {
                "commit_id": UUID(),
                "entries": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["staged_key", "name"],
                        "additionalProperties": false,
                        "properties": {"staged_key": UUID(), "name": NAME(), "client_mtime": TIME()}
                    }
                }
            }
        })
    },
};

pub(super) const BATCH_RESULT: SchemaRef = SchemaRef {
    name: "LinkBatchResult",
    build: || {
        json!({
            "type": "object",
            "required": ["entries"],
            "properties": {
                "entries": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["status"],
                        "properties": {
                            "status": {"type": "string", "enum": ["received", "entry_error"]},
                            "code": {"type": "string"}
                        }
                    }
                }
            }
        })
    },
};
