//! The JSON of the admin routes. A listing never carries an invite token: the plaintext is in the create answer
//! only (`InviteService` stores its hash).

use contracts::{
    AccountState, AccountStatus, AdminUserPage, CreatedInvite, HealthReport, HealthStatus,
    InviteInfo, Role, ServerSpace, SignInCheck,
};
use serde_json::{Value, json};

use crate::json_body::{self, optional, required, text};
use crate::registry::SchemaRef;
use crate::registry::account::role;
use sc_clock::rfc3339;

fn parse_role(value: &Value) -> Option<Role> {
    match value.as_str()? {
        "user" => Some(Role::User),
        "admin" => Some(Role::Admin),
        _ => None,
    }
}

fn parse_state(value: &Value) -> Option<AccountState> {
    match value.as_str()? {
        "active" => Some(AccountState::Active),
        "disabled" => Some(AccountState::Disabled),
        _ => None,
    }
}

/// `{role?, state?}`; a `null` is the same as an absent member. 07 says what neither member means.
pub(super) fn update_request(body: &Value) -> Option<(Option<Role>, Option<AccountState>)> {
    let members = json_body::object(body, &["role", "state"])?;
    Some((
        optional(members, "role", parse_role)?,
        optional(members, "state", parse_state)?,
    ))
}

/// `{limit}`: a whole number of bytes, or `null` to restore the installation default.
pub(super) fn quota_request(body: &Value) -> Option<Option<i64>> {
    let [limit] = json_body::fields(body, ["limit"])?;
    if limit.is_null() {
        return Some(None);
    }
    limit.as_i64().map(Some)
}

/// `{note}` of an invite.
pub(super) fn invite_request(body: &Value) -> Option<String> {
    let members = json_body::object(body, &["note"])?;
    required(members, "note", text)
}

fn status(status: AccountStatus) -> &'static str {
    match status {
        AccountStatus::Active => "active",
        AccountStatus::Disabled => "disabled",
        AccountStatus::Deleting => "deleting",
    }
}

fn sign_in_check(check: SignInCheck) -> Value {
    let (state, at) = match check {
        SignInCheck::NotChecked => ("not_checked", None),
        SignInCheck::Confirmed(at) => ("confirmed", Some(at)),
        SignInCheck::Refused(at) => ("refused", Some(at)),
    };
    json!({"state": state, "at": at.map(rfc3339)})
}

/// An item's `limit` of `null` stands for `default_quota_bytes`, or for the shared space when that is `null` too.
pub(super) fn user_list(page: &AdminUserPage) -> Value {
    let items: Vec<Value> = page
        .items
        .iter()
        .map(|user| {
            json!({
                "id": user.account,
                "display_name": user.display_name,
                "role": role(user.role),
                "state": status(user.state),
                "last_login": user.last_login.map(rfc3339),
                "sign_in_check": sign_in_check(user.sign_in_check),
                "used": user.used,
                "limit": user.limit,
            })
        })
        .collect();
    json!({
        "items": items,
        "default_quota_bytes": page.default_quota_bytes,
        "shared_free_bytes": page.shared_free_bytes,
    })
}

/// The name of the main server where a data server has its id.
pub(super) const MAIN_SERVER: &str = "main";

pub(super) fn space_limits(space: &ServerSpace) -> Value {
    let items: Vec<Value> = space
        .limits
        .iter()
        .map(|item| {
            let server = item
                .data_server
                .map_or_else(|| MAIN_SERVER.to_owned(), |id| id.to_string());
            json!({"server": server, "limit": item.limit_bytes})
        })
        .collect();
    json!({"items": items, "main_disk_bytes": space.main_disk_bytes})
}

pub(super) fn health(report: &HealthReport) -> Value {
    let items: Vec<Value> = report
        .items
        .iter()
        .map(|(name, item)| {
            let word = match item.status {
                HealthStatus::Ok => "ok",
                HealthStatus::Degraded => "degraded",
                HealthStatus::Down => "down",
            };
            json!({"name": name, "status": word, "detail": item.detail})
        })
        .collect();
    json!({"items": items})
}

/// The plaintext token, shown once, its expiry and the link the admin hands over (`url` carries the token too).
pub(super) fn created_invite(invite: &CreatedInvite, url: &str) -> Value {
    json!({
        "token": invite.token.0.expose(),
        "expires_at": rfc3339(invite.expires_at),
        "url": url,
    })
}

pub(super) fn invite_list(invites: &[InviteInfo]) -> Value {
    let items: Vec<Value> = invites
        .iter()
        .map(|invite| {
            json!({
                "id": invite.id,
                "note": invite.note,
                "created_at": rfc3339(invite.created_at),
                "expires_at": rfc3339(invite.expires_at),
                "redeemed_at": invite.redeemed_at.map(rfc3339),
            })
        })
        .collect();
    json!({"items": items})
}

pub(super) const USER_LIST: SchemaRef = SchemaRef {
    name: "AdminUserList",
    build: || {
        json!({
            "type": "object",
            "required": ["items", "default_quota_bytes", "shared_free_bytes"],
            "properties": {
                "default_quota_bytes": {"type": ["integer", "null"], "description": "Bytes; the installation default that an item's null limit stands for. Null when people without a limit share the free space."},
                "shared_free_bytes": {"type": ["integer", "null"], "description": "Bytes free for people without a limit; null when an installation default is set."},
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "display_name", "role", "state", "used", "sign_in_check"],
                        "properties": {
                            "id": {"type": "string", "format": "uuid"},
                            "display_name": {"type": "string"},
                            "role": {"type": "string", "enum": ["user", "admin"]},
                            "state": {"type": "string", "enum": ["active", "disabled", "deleting"]},
                            "last_login": {"type": ["string", "null"]},
                            "sign_in_check": {
                                "type": "object",
                                "description": "Whether the sign-in provider still accepts the person: the last confirmation, or the refusal that signed them out.",
                                "required": ["state", "at"],
                                "properties": {
                                    "state": {"type": "string", "enum": ["not_checked", "confirmed", "refused"]},
                                    "at": {"type": ["string", "null"], "description": "Null when not checked."}
                                }
                            },
                            "used": {"type": "integer"},
                            "limit": {"type": ["integer", "null"], "description": "Null when the person has no limit of their own."}
                        }
                    }
                }
            }
        })
    },
};

pub(super) const UPDATE_REQUEST: SchemaRef = SchemaRef {
    name: "AdminUserUpdate",
    build: || {
        json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "role": {"type": ["string", "null"], "enum": ["user", "admin", null]},
                "state": {"type": ["string", "null"], "enum": ["active", "disabled", null]}
            }
        })
    },
};

pub(super) const QUOTA_REQUEST: SchemaRef = SchemaRef {
    name: "AdminQuotaUpdate",
    build: || {
        json!({
            "type": "object",
            "required": ["limit"],
            "additionalProperties": false,
            "properties": {"limit": {"type": ["integer", "null"], "description": "Bytes; null restores the installation default."}}
        })
    },
};

pub(super) const SPACE_LIMIT_REQUEST: SchemaRef = SchemaRef {
    name: "AdminSpaceLimitUpdate",
    build: || {
        json!({
            "type": "object",
            "required": ["limit"],
            "additionalProperties": false,
            "properties": {"limit": {"type": ["integer", "null"], "description": "Bytes; null removes the limit, so only the server's disk limits its files."}}
        })
    },
};

pub(super) const SPACE_LIMIT_LIST: SchemaRef = SchemaRef {
    name: "AdminSpaceLimits",
    build: || {
        json!({
            "type": "object",
            "required": ["items", "main_disk_bytes"],
            "properties": {"main_disk_bytes": {"type": "integer", "description": "The size of the disk that holds the main server's files, used or not."}, "items": {"type": "array", "items": {
                "type": "object",
                "required": ["server", "limit"],
                "properties": {
                    "server": {"type": "string", "description": "`main` or a data server's id."},
                    "limit": {"type": "integer", "description": "Bytes the files of the server may take together."}
                }
            }}}
        })
    },
};

pub(super) const HEALTH: SchemaRef = SchemaRef {
    name: "AdminHealth",
    build: || {
        json!({
            "type": "object",
            "required": ["items"],
            "properties": {
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["name", "status", "detail"],
                        "properties": {
                            "name": {"type": "string"},
                            "status": {"type": "string", "enum": ["ok", "degraded", "down"]},
                            "detail": {"type": "string"}
                        }
                    }
                }
            }
        })
    },
};

pub(super) const INVITE_REQUEST: SchemaRef = SchemaRef {
    name: "InviteRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["note"],
            "additionalProperties": false,
            "properties": {"note": {"type": "string"}}
        })
    },
};

pub(super) const CREATED_INVITE: SchemaRef = SchemaRef {
    name: "CreatedInvite",
    build: || {
        json!({
            "type": "object",
            "required": ["token", "expires_at", "url"],
            "properties": {
                "token": {"type": "string", "description": "Shown once; no other answer carries it."},
                "expires_at": {"type": "string", "description": "When the invite stops being redeemable (RFC 3339)."},
                "url": {"type": "string", "description": "The invite page with the token in its fragment: <public_url>/invite#<token>. Shown once, like the token."}
            }
        })
    },
};

pub(super) const INVITE_LIST: SchemaRef = SchemaRef {
    name: "InviteList",
    build: || {
        json!({
            "type": "object",
            "required": ["items"],
            "properties": {
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "note", "created_at", "expires_at"],
                        "properties": {
                            "id": {"type": "string", "format": "uuid"},
                            "note": {"type": "string"},
                            "created_at": {"type": "string"},
                            "expires_at": {"type": "string"},
                            "redeemed_at": {"type": ["string", "null"]}
                        }
                    }
                }
            }
        })
    },
};
