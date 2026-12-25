//! The JSON of the account routes. `QuotaView` is shared with the admin routes' wording: the limit is `null` when
//! the account has none of its own.

use contracts::{AccountView, DeletionAccepted, QuotaView, Role};
use serde_json::{Value, json};

use crate::json_body;
use crate::registry::SchemaRef;
use sc_clock::rfc3339;

/// `{confirmation}` of an account deletion request.
pub(super) fn deletion_request(body: &Value) -> Option<String> {
    let [confirmation] = json_body::fields(body, ["confirmation"])?;
    json_body::text(confirmation)
}

pub(in crate::registry) fn role(role: Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Admin => "admin",
    }
}

pub(super) fn quota(quota: &QuotaView) -> Value {
    json!({
        "limit_bytes": quota.limit_bytes,
        "effective_limit": quota.effective_limit,
        "used": quota.used,
        "reserved": quota.reserved,
        "shared_free": quota.shared_free,
    })
}

pub(super) fn account(view: &AccountView) -> Value {
    let identities: Vec<Value> = view
        .identities
        .iter()
        .map(|identity| {
            json!({
                "provider": identity.provider,
                "email": identity.email,
                "last_login_at": identity.last_login.map(rfc3339),
            })
        })
        .collect();
    json!({
        "id": view.id,
        "display_name": view.display_name,
        "role": role(view.role),
        "identities": identities,
        "quota": quota(&view.quota),
        "root_node_id": view.root_node_id,
        "activity_kept_days": view.activity_kept_days,
    })
}

pub(in crate::registry) fn deletion(accepted: &DeletionAccepted) -> Value {
    json!({"deadline": rfc3339(accepted.deadline)})
}

fn quota_schema() -> Value {
    json!({
        "type": "object",
        "required": ["limit_bytes", "effective_limit", "used", "reserved", "shared_free"],
        "properties": {
            "limit_bytes": {"type": ["integer", "null"], "description": "The account's own limit; null when it has none."},
            "effective_limit": {"type": "integer", "description": "The own limit, else the installation default, else used + reserved + shared_free."},
            "used": {"type": "integer"},
            "reserved": {"type": "integer"},
            "shared_free": {"type": ["integer", "null"], "description": "Bytes free for everybody on this server; null when a limit holds the account."}
        }
    })
}

pub(super) const QUOTA: SchemaRef = SchemaRef {
    name: "Quota",
    build: quota_schema,
};

pub(super) const ACCOUNT: SchemaRef = SchemaRef {
    name: "Account",
    build: || {
        json!({
            "type": "object",
            "required": ["id", "display_name", "role", "identities", "quota", "root_node_id", "activity_kept_days"],
            "properties": {
                "id": {"type": "string", "format": "uuid"},
                "display_name": {"type": "string"},
                "role": {"type": "string", "enum": ["user", "admin"]},
                "identities": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["provider", "last_login_at"],
                        "properties": {
                            "provider": {"type": "string"},
                            "email": {"type": ["string", "null"]},
                            "last_login_at": {"type": ["string", "null"], "description": "RFC 3339 UTC of the last sign-in through this identity; null when it never signed in."}
                        }
                    }
                },
                "quota": quota_schema(),
                "root_node_id": {"type": "string", "format": "uuid"},
                "activity_kept_days": {"type": ["integer", "null"], "description": "For how many days administrators can see the activity log; null when it is kept for ever."}
            }
        })
    },
};

pub(super) const DELETION_REQUEST: SchemaRef = SchemaRef {
    name: "AccountDeletionRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["confirmation"],
            "additionalProperties": false,
            "properties": {"confirmation": {"type": "string"}}
        })
    },
};

pub(in crate::registry) const DELETION: SchemaRef = SchemaRef {
    name: "AccountDeletionAccepted",
    build: || {
        json!({
            "type": "object",
            "required": ["deadline"],
            "properties": {"deadline": {"type": "string", "description": "RFC 3339 UTC; the account is erased by then."}}
        })
    },
};
