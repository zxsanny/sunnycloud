//! The wire shapes of the trash.

use contracts::{Placement, TrashItem, TrashPage, TrashRestored};
use sc_clock::rfc3339;
use serde_json::{Value, json};

use crate::registry::SchemaRef;
use crate::registry::tree::wire::kind;

pub(super) const DEFAULT_LIMIT: u32 = 100;
pub(super) const MAX_LIMIT: u32 = 1000;

fn item(item: &TrashItem) -> Value {
    json!({
        "node_id": item.node_id,
        "parent_id": item.parent_id,
        "kind": kind(item.kind),
        "name": item.name,
        "size": item.size,
        "deleted_at": rfc3339(item.deleted_at),
        "restorable_until": rfc3339(item.restorable_until),
        "vault": item.vault,
    })
}

pub(super) fn page(page: &TrashPage) -> Value {
    let items: Vec<Value> = page.items.iter().map(item).collect();
    json!({"items": items, "next": page.next})
}

pub(super) fn restored(restored: &TrashRestored) -> Value {
    json!({
        "node_id": restored.node_id,
        "parent_id": restored.parent_id,
        "name": restored.name,
        "placement": match restored.placement {
            Placement::Original => "original",
            Placement::Restored => "restored",
        },
        "nodes": restored.nodes,
    })
}

fn item_schema() -> Value {
    json!({
        "type": "object",
        "required": ["node_id", "parent_id", "kind", "name", "size", "deleted_at", "restorable_until", "vault"],
        "properties": {
            "node_id": {"type": "string", "format": "uuid"},
            "parent_id": {"type": "string", "format": "uuid"},
            "kind": {"type": "string", "enum": ["file", "folder"]},
            "name": {"type": "string"},
            "size": {"type": ["integer", "null"], "description": "A file's size; null for a folder."},
            "deleted_at": {"type": "string", "format": "date-time"},
            "restorable_until": {"type": "string", "format": "date-time"},
            "vault": {"type": "boolean", "description": "A vault root; nothing inside a vault is listed."}
        }
    })
}

pub(super) const TRASH_PAGE: SchemaRef = SchemaRef {
    name: "TrashPage",
    build: || {
        json!({
            "type": "object",
            "required": ["items", "next"],
            "properties": {
                "items": {"type": "array", "items": item_schema()},
                "next": {"type": ["string", "null"], "description": "Pass as `after` for the next page."}
            }
        })
    },
};

pub(super) const RESTORED: SchemaRef = SchemaRef {
    name: "TrashRestored",
    build: || {
        json!({
            "type": "object",
            "required": ["node_id", "parent_id", "name", "placement", "nodes"],
            "properties": {
                "node_id": {"type": "string", "format": "uuid"},
                "parent_id": {"type": "string", "format": "uuid"},
                "name": {"type": "string", "description": "A conflict-copy name when its own was taken."},
                "placement": {"type": "string", "enum": ["original", "restored"]},
                "nodes": {"type": "integer", "description": "The item and everything restored with it."}
            }
        })
    },
};

pub(super) fn emptied(erased: u64) -> Value {
    json!({"erased": erased})
}

pub(super) const EMPTIED: SchemaRef = SchemaRef {
    name: "TrashEmptied",
    build: || {
        json!({
            "type": "object",
            "required": ["erased"],
            "properties": {
                "erased": {"type": "integer", "description": "How many trash items were deleted for good."}
            }
        })
    },
};
