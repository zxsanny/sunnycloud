//! The JSON of sharing with users (`user_shares.md`, HTTP section).

use contracts::{Person, ReceivedShare, ShareEmail, ShareMember, ShareRole};
use sc_clock::rfc3339;
use serde_json::{Value, json};

use crate::registry::SchemaRef;
use crate::registry::tree::wire::{node_schema, node_view};

const VIEWER: &str = "viewer";
const EDITOR: &str = "editor";

fn role(role: ShareRole) -> &'static str {
    match role {
        ShareRole::Viewer => VIEWER,
        ShareRole::Editor => EDITOR,
    }
}

/// `{role}`: `viewer` or `editor`; anything else is `None`.
pub(crate) fn grant_request(body: &Value) -> Option<ShareRole> {
    let [role] = crate::json_body::fields(body, ["role"])?;
    match role.as_str()? {
        VIEWER => Some(ShareRole::Viewer),
        EDITOR => Some(ShareRole::Editor),
        _ => None,
    }
}

pub(super) fn person_list(people: &[Person]) -> Value {
    let items: Vec<Value> = people
        .iter()
        .map(|person| {
            json!({
                "id": person.id,
                "name": person.name,
                "joined_at": person.joined_at.map(rfc3339),
            })
        })
        .collect();
    json!({"items": items})
}

pub(crate) fn member_list(members: &[ShareMember]) -> Value {
    let items: Vec<Value> = members
        .iter()
        .map(|member| {
            json!({
                "member_id": member.member_id,
                "name": member.name,
                "joined_at": member.joined_at.map(rfc3339),
                "role": role(member.role),
                "created_at": rfc3339(member.created_at),
            })
        })
        .collect();
    json!({"items": items})
}

pub(super) fn received_list(shares: &[ReceivedShare]) -> Value {
    let items: Vec<Value> = shares
        .iter()
        .map(|share| {
            json!({
                "share_id": share.share_id,
                "owner_id": share.owner_id,
                "owner_name": share.owner_name,
                "role": role(share.role),
                "created_at": rfc3339(share.created_at),
                "item": node_view(&share.item),
            })
        })
        .collect();
    json!({"items": items})
}

pub(crate) fn role_schema() -> Value {
    json!({"type": "string", "enum": [VIEWER, EDITOR]})
}

pub(crate) fn joined_schema() -> Value {
    json!({
        "type": ["string", "null"],
        "format": "date-time",
        "description": "When the account was made; null when no other account has this name."
    })
}

/// `{items: [...]}` whose items are objects with `properties`.
fn list_schema(required: &[&str], properties: &Value) -> Value {
    json!({
        "type": "object",
        "required": ["items"],
        "properties": {
            "items": {
                "type": "array",
                "items": {"type": "object", "required": required, "properties": properties}
            }
        }
    })
}

pub(super) const PERSON_LIST: SchemaRef = SchemaRef {
    name: "PersonList",
    build: || {
        list_schema(
            &["id", "name", "joined_at"],
            &json!({
                "id": {"type": "string", "format": "uuid"},
                "name": {"type": "string"},
                "joined_at": joined_schema()
            }),
        )
    },
};

pub(super) const MEMBER_LIST: SchemaRef = SchemaRef {
    name: "ShareMemberList",
    build: || {
        list_schema(
            &["member_id", "name", "joined_at", "role", "created_at"],
            &json!({
                "member_id": {"type": "string", "format": "uuid"},
                "name": {"type": "string"},
                "joined_at": joined_schema(),
                "role": role_schema(),
                "created_at": {"type": "string", "format": "date-time"}
            }),
        )
    },
};

pub(super) const RECEIVED_LIST: SchemaRef = SchemaRef {
    name: "ReceivedShareList",
    build: || {
        list_schema(
            &[
                "share_id",
                "owner_id",
                "owner_name",
                "role",
                "created_at",
                "item",
            ],
            &json!({
                "share_id": {"type": "string", "format": "uuid"},
                "owner_id": {"type": "string", "format": "uuid"},
                "owner_name": {"type": "string"},
                "role": role_schema(),
                "created_at": {"type": "string", "format": "date-time"},
                "item": node_schema()
            }),
        )
    },
};

pub(super) const GRANT_REQUEST: SchemaRef = SchemaRef {
    name: "ShareMemberRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["role"],
            "additionalProperties": false,
            "properties": {"role": role_schema()}
        })
    },
};

/// `{emailed}`: null when no mail was due. It never says why a mail was not sent.
pub(super) fn granted(email: ShareEmail) -> Value {
    let emailed = match email {
        ShareEmail::NotDue => None,
        ShareEmail::Sent => Some(true),
        ShareEmail::NotSent => Some(false),
    };
    json!({"emailed": emailed})
}

pub(super) const GRANTED: SchemaRef = SchemaRef {
    name: "ShareGranted",
    build: || {
        json!({
            "type": "object",
            "required": ["emailed"],
            "properties": {
                "emailed": {
                    "type": ["boolean", "null"],
                    "description": "Whether the person was told by email about a vault newly shared with them; null when no email was due."
                }
            }
        })
    },
};
