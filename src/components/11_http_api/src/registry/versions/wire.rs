//! The wire shapes of the version history.

use std::collections::HashMap;

use contracts::{FileVersion, VersionPage};
use sc_clock::rfc3339;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::registry::SchemaRef;

pub(super) const DEFAULT_LIMIT: u32 = 100;
pub(super) const MAX_LIMIT: u32 = 1000;

fn version(version: &FileVersion, names: &HashMap<Uuid, String>) -> Value {
    json!({
        "revision_id": version.revision_id,
        "size": version.size,
        "created_at": rfc3339(version.created_at),
        "kept_until": version.kept_until.map(rfc3339),
        "author": version.author.map(|id| json!({
            "account_id": id,
            "name": names.get(&id).map_or("", String::as_str),
        })),
        "through_upload_link": version.upload_link.is_some(),
    })
}

pub(super) fn page(page: &VersionPage, names: &HashMap<Uuid, String>) -> Value {
    let earlier: Vec<Value> = page
        .earlier
        .iter()
        .map(|item| version(item, names))
        .collect();
    json!({
        "current": version(&page.current, names),
        "earlier": earlier,
        "next": page.next,
    })
}

fn version_schema() -> Value {
    json!({
        "type": "object",
        "required": ["revision_id", "size", "created_at", "kept_until", "author", "through_upload_link"],
        "properties": {
            "revision_id": {"type": "string", "format": "uuid"},
            "size": {"type": "integer"},
            "created_at": {"type": "string", "format": "date-time"},
            "kept_until": {"type": ["string", "null"], "format": "date-time", "description": "When it may be removed; null for the current version."},
            "author": {
                "type": ["object", "null"],
                "description": "The person the file is shared with who saved it; null for the owner and for a visitor.",
                "required": ["account_id", "name"],
                "properties": {
                    "account_id": {"type": "string", "format": "uuid"},
                    "name": {"type": "string"}
                }
            },
            "through_upload_link": {"type": "boolean", "description": "Sent by a visitor through an upload link."}
        }
    })
}

pub(super) const VERSION_PAGE: SchemaRef = SchemaRef {
    name: "VersionPage",
    build: || {
        json!({
            "type": "object",
            "required": ["current", "earlier", "next"],
            "properties": {
                "current": version_schema(),
                "earlier": {"type": "array", "items": version_schema()},
                "next": {"type": ["string", "null"], "description": "Pass as `after` for the following page."}
            }
        })
    },
};
