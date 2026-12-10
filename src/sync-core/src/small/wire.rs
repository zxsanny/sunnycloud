//! The two routes of the small-file path. Both are idempotent (by staged key and by `commit_id`), so both use the
//! default number of sends.

use bytes::Bytes;
use serde_json::{Map, Value, json};
use sync_core_proto::{BatchCommit, BatchResult, Hash32, Staged};
use uuid::Uuid;

use crate::error::SyncError;
use crate::request::{Method, Request, RequestPath};
use crate::tree_ops::{decode, send};

/// `PUT /api/v1/staged-uploads/{staged_key}`; the 2xx body is the staged row.
pub(crate) async fn stage_small(
    path: &RequestPath,
    staged_key: Uuid,
    bytes: Bytes,
    hash: &Hash32,
) -> Result<Staged, SyncError> {
    let request = Request {
        method: Method::Put,
        target: format!("/api/v1/staged-uploads/{staged_key}"),
        headers: vec![
            (
                "content-type".to_owned(),
                "application/octet-stream".to_owned(),
            ),
            ("x-blake3".to_owned(), hash.to_string()),
        ],
        body: bytes,
        max_attempts: path.default_attempts(),
    };
    decode("stage_small", send(path, "stage_small", request).await?)
}

/// The body of `POST /api/v1/commits:batch` (`api_v1_surface.md` § Commits): `{commit_id, entries:
/// [{staged_key, parent_id, name, base_revision?, client_mtime?, client_meta?, import_hint?}]}`. The server takes
/// no other member (an unknown one makes the body malformed): the entry's `file_hash` stays local, as the staged
/// row already carries the checked hash, and a member the host left `None` is left out.
fn batch_body(commit: &BatchCommit) -> Value {
    let mut entries = Vec::with_capacity(commit.entries.len());
    for entry in &commit.entries {
        let mut member = Map::new();
        member.insert("staged_key".to_owned(), json!(entry.staged_key));
        member.insert("parent_id".to_owned(), json!(entry.parent));
        member.insert("name".to_owned(), json!(entry.name));
        if let Some(base) = entry.base_revision {
            member.insert("base_revision".to_owned(), json!(base));
        }
        if let Some(mtime) = &entry.client_mtime {
            member.insert("client_mtime".to_owned(), json!(mtime));
        }
        if let Some(meta) = &entry.client_meta {
            member.insert("client_meta".to_owned(), meta.clone());
        }
        if let Some(hint) = entry.import_hint {
            member.insert("import_hint".to_owned(), Value::Bool(hint));
        }
        entries.push(Value::Object(member));
    }
    json!({ "commit_id": commit.commit_id, "entries": entries })
}

/// `POST /api/v1/commits:batch`. A repeated `commit_id` with the same entries returns the stored response.
pub(crate) async fn batch_commit(
    path: &RequestPath,
    commit: &BatchCommit,
) -> Result<BatchResult, SyncError> {
    let body = batch_body(commit).to_string().into_bytes();
    let request = Request {
        method: Method::Post,
        target: "/api/v1/commits:batch".to_owned(),
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Bytes::from(body),
        max_attempts: path.default_attempts(),
    };
    decode("batch_commit", send(path, "batch_commit", request).await?)
}
