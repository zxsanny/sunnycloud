//! The JSON of the data server routes. Keys, the join code and tokens travel as text (base64 for bytes, standard
//! alphabet with padding as the vault header does); no answer other than the one that mints a secret carries one.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use contracts::{
    AddedDataServer, Confirmed, DataServerPublicKey, DataServerState, DataServerView, Enrolled,
    Holder, KeyGate, PieceOutcome, RECIPIENT_PUBLIC_KEY_LEN, RepairOutcome, RepairPage,
    SealedBundle, WantedPage,
};
use sc_error::CorrelationId;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::json_body::{self, malformed};
use crate::problem::ApiProblem;
use crate::registry::SchemaRef;
use sc_clock::rfc3339;

/// The most key ids one confirmation may list; a ring holds a handful.
const MAX_KEY_IDS: usize = 256;
/// The longest join code the exchange reads; a code is far shorter, the cap only bounds the text.
const MAX_JOIN_CODE: usize = 256;

/// The join exchange body, read from bytes: `{join_code, public_key}` with the key in base64. Any fault gives `None`:
/// the route answers every refused exchange alike.
pub(super) fn join_request(bytes: &[u8]) -> Option<(String, DataServerPublicKey)> {
    let body: Value = serde_json::from_slice(bytes).ok()?;
    let members = json_body::object(&body, &["join_code", "public_key"])?;
    let code = json_body::required(members, "join_code", json_body::text)?;
    let key = json_body::required(members, "public_key", json_body::text)?;
    if code.is_empty() || code.len() > MAX_JOIN_CODE {
        return None;
    }
    let key: [u8; RECIPIENT_PUBLIC_KEY_LEN] = STANDARD.decode(key).ok()?.try_into().ok()?;
    Some((code, DataServerPublicKey(key)))
}

/// `{key_ids: [integer]}` of a confirmation.
pub(super) fn confirm_request(
    body: &Value,
    request_id: CorrelationId,
) -> Result<Vec<i16>, ApiProblem> {
    let [ids] = json_body::fields(body, ["key_ids"]).ok_or_else(|| malformed(request_id))?;
    let ids = ids.as_array().ok_or_else(|| malformed(request_id))?;
    if ids.len() > MAX_KEY_IDS {
        return Err(ApiProblem::validation("key_ids", "too_many", request_id));
    }
    ids.iter()
        .map(|id| id.as_i64().and_then(|id| i16::try_from(id).ok()))
        .collect::<Option<Vec<i16>>>()
        .ok_or_else(|| ApiProblem::validation("key_ids", "out_of_range", request_id))
}

/// The body of an action that takes nothing: an empty object, so a stray member is a 400 like everywhere else.
pub(super) fn no_members(body: &Value) -> bool {
    json_body::object(body, &[]).is_some()
}

/// `{name}` of an added data server.
pub(super) fn add_request(body: &Value) -> Option<String> {
    let members = json_body::object(body, &["name"])?;
    json_body::required(members, "name", json_body::text)
}

pub(super) fn enrolled(enrolled: &Enrolled) -> Value {
    json!({"data_server_id": enrolled.id, "token": enrolled.token.expose()})
}

pub(super) fn bundle(bundle: &SealedBundle) -> Value {
    json!({"version": bundle.version, "sealed": STANDARD.encode(&bundle.sealed)})
}

pub(super) fn confirmed(confirmed: Confirmed) -> Value {
    json!({"password_live": confirmed.password_live})
}

fn holder(holder: &Holder) -> Value {
    match holder {
        Holder::Main => json!({"kind": "main"}),
        Holder::DataServer(id) => json!({"kind": "data_server", "id": id}),
    }
}

pub(super) fn wanted(page: &WantedPage) -> Value {
    let items: Vec<Value> = page
        .items
        .iter()
        .map(|blob| {
            json!({
                "blob_id": blob.blob_id,
                "stored_len": blob.stored_len,
                "master_key_id": blob.master_key_id,
                "holders": blob.holders.iter().map(holder).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"items": items, "next": page.next})
}

pub(super) fn repair_needs(page: &RepairPage) -> Value {
    let items: Vec<Value> = page
        .items
        .iter()
        .map(|need| json!({"blob_id": need.blob_id, "master_key_id": need.master_key_id}))
        .collect();
    json!({"items": items, "next": page.next})
}

pub(super) fn piece_answer(outcome: PieceOutcome) -> Value {
    match outcome {
        PieceOutcome::Staged { received } => json!({"status": "staged", "received": received}),
        PieceOutcome::Finished(outcome) => {
            let outcome = match outcome {
                RepairOutcome::Repaired => "repaired",
                RepairOutcome::KeptHeld => "kept_held",
                RepairOutcome::Rejected => "rejected",
            };
            json!({"status": "done", "outcome": outcome})
        }
    }
}

pub(super) fn added(added: &AddedDataServer) -> Value {
    json!({
        "id": added.id,
        "join_code": added.join_code.expose(),
        "join_code_expires_at": rfc3339(added.join_code_expires_at),
    })
}

fn state(state: DataServerState) -> &'static str {
    match state {
        DataServerState::WaitingForJoin => "waiting_for_join",
        DataServerState::Enrolled => "enrolled",
        DataServerState::Revoked => "revoked",
    }
}

/// Never a hash, a token or a key: `DataServerView` has none.
pub(super) fn data_server_list(servers: &[DataServerView]) -> Value {
    let items: Vec<Value> = servers
        .iter()
        .map(|server| {
            json!({
                "id": server.id,
                "name": server.name,
                "state": state(server.state),
                "added_at": rfc3339(server.added_at),
                "enrolled_at": server.enrolled_at.map(rfc3339),
                "revoked_at": server.revoked_at.map(rfc3339),
                "last_contact_at": server.last_contact_at.map(rfc3339),
                "bundle_version": server.bundle_version,
                "confirmed_key_ids": server.confirmed_key_ids,
                "needs_new_enrolment": server.needs_new_enrolment,
            })
        })
        .collect();
    json!({"items": items})
}

pub(super) fn gate(gate: &KeyGate) -> Value {
    let missing: Vec<&Uuid> = gate.missing.iter().collect();
    json!({
        "key_id": gate.key_id,
        "missing": missing,
        "overridden": gate.overridden,
        "may_become_current": gate.may_become_current(),
    })
}

pub(super) const JOIN_REQUEST: SchemaRef = SchemaRef {
    name: "DataServerJoinRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["join_code", "public_key"],
            "additionalProperties": false,
            "properties": {
                "join_code": {"type": "string", "description": "The one-time code the admin page showed."},
                "public_key": {"type": "string", "description": "The data server's public key, standard base64."}
            }
        })
    },
};

pub(super) const ENROLLED: SchemaRef = SchemaRef {
    name: "DataServerEnrolled",
    build: || {
        json!({
            "type": "object",
            "required": ["data_server_id", "token"],
            "properties": {
                "data_server_id": {"type": "string", "format": "uuid"},
                "token": {"type": "string", "description": "The data server's own bearer token; shown once."}
            }
        })
    },
};

pub(super) const BUNDLE: SchemaRef = SchemaRef {
    name: "DataServerKeyBundle",
    build: || {
        json!({
            "type": "object",
            "required": ["version", "sealed"],
            "properties": {
                "version": {"type": "integer", "minimum": 0},
                "sealed": {"type": "string", "description": "The key bundle sealed to this data server's public key, standard base64."}
            }
        })
    },
};

pub(super) const CONFIRM_REQUEST: SchemaRef = SchemaRef {
    name: "DataServerKeyConfirmation",
    build: || {
        json!({
            "type": "object",
            "required": ["key_ids"],
            "additionalProperties": false,
            "properties": {"key_ids": {"type": "array", "items": {"type": "integer"}}}
        })
    },
};

pub(super) fn readiness(release: &str, newest_key_held: bool) -> Value {
    json!({"release": release, "newest_key_held": newest_key_held})
}

pub(super) const READINESS: SchemaRef = SchemaRef {
    name: "DataServerReadiness",
    build: || {
        json!({
            "type": "object",
            "required": ["release", "newest_key_held"],
            "properties": {
                "release": {"type": "string", "description": "The release the main server runs."},
                "newest_key_held": {"type": "boolean", "description": "Whether the calling data server confirmed the newest master key of the main server's ring; false before its first confirmation."}
            }
        })
    },
};

pub(super) const CONFIRMED: SchemaRef = SchemaRef {
    name: "DataServerKeyConfirmed",
    build: || {
        json!({
            "type": "object",
            "required": ["password_live"],
            "properties": {"password_live": {"type": "boolean"}}
        })
    },
};

pub(super) const WANTED: SchemaRef = SchemaRef {
    name: "DataServerWantedPage",
    build: || {
        json!({
            "type": "object",
            "required": ["items", "next"],
            "properties": {
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["blob_id", "stored_len", "master_key_id", "holders"],
                        "properties": {
                            "blob_id": {"type": "string", "format": "uuid"},
                            "stored_len": {"type": "integer", "minimum": 0},
                            "master_key_id": {"type": "integer"},
                            "holders": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "required": ["kind"],
                                    "properties": {
                                        "kind": {"type": "string", "enum": ["main", "data_server"]},
                                        "id": {"type": "string", "format": "uuid"}
                                    }
                                }
                            }
                        }
                    }
                },
                "next": {"type": ["string", "null"], "format": "uuid"}
            }
        })
    },
};

pub(super) const REPAIR_NEEDS: SchemaRef = SchemaRef {
    name: "DataServerRepairNeedsPage",
    build: || {
        json!({
            "type": "object",
            "required": ["items", "next"],
            "properties": {
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["blob_id", "master_key_id"],
                        "properties": {
                            "blob_id": {"type": "string", "format": "uuid"},
                            "master_key_id": {"type": "integer"}
                        }
                    }
                },
                "next": {"type": ["string", "null"], "format": "uuid"}
            }
        })
    },
};

pub(in crate::registry) const PIECE_ANSWER: SchemaRef = SchemaRef {
    name: "DataServerRepairPieceAnswer",
    build: || {
        json!({
            "type": "object",
            "required": ["status"],
            "properties": {
                "status": {"type": "string", "enum": ["staged", "done"]},
                "received": {"type": "integer", "minimum": 0, "description": "With `staged`: the bytes the main server holds; the next piece starts there."},
                "outcome": {"type": "string", "enum": ["repaired", "kept_held", "rejected"], "description": "With `done`."}
            }
        })
    },
};

pub(in crate::registry) const NO_MEMBERS: SchemaRef = SchemaRef {
    name: "NoMembers",
    build: || {
        json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {}
        })
    },
};

pub(super) const ADD_REQUEST: SchemaRef = SchemaRef {
    name: "AddDataServerRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["name"],
            "additionalProperties": false,
            "properties": {"name": {"type": "string", "maxLength": 100}}
        })
    },
};

pub(super) const ADDED: SchemaRef = SchemaRef {
    name: "AddedDataServer",
    build: || {
        json!({
            "type": "object",
            "required": ["id", "join_code", "join_code_expires_at"],
            "properties": {
                "id": {"type": "string", "format": "uuid"},
                "join_code": {"type": "string", "description": "Shown once; no other answer carries it."},
                "join_code_expires_at": {"type": "string", "description": "RFC 3339."}
            }
        })
    },
};

pub(super) const DATA_SERVER_LIST: SchemaRef = SchemaRef {
    name: "DataServerList",
    build: || {
        json!({
            "type": "object",
            "required": ["items"],
            "properties": {
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "name", "state", "added_at", "confirmed_key_ids", "needs_new_enrolment"],
                        "properties": {
                            "id": {"type": "string", "format": "uuid"},
                            "name": {"type": "string"},
                            "state": {"type": "string", "enum": ["waiting_for_join", "enrolled", "revoked"]},
                            "added_at": {"type": "string"},
                            "enrolled_at": {"type": ["string", "null"]},
                            "revoked_at": {"type": ["string", "null"]},
                            "last_contact_at": {"type": ["string", "null"]},
                            "bundle_version": {"type": ["integer", "null"]},
                            "confirmed_key_ids": {"type": "array", "items": {"type": "integer"}},
                            "needs_new_enrolment": {"type": "boolean"}
                        }
                    }
                }
            }
        })
    },
};

pub(super) const KEY_GATE: SchemaRef = SchemaRef {
    name: "DataServerKeyGate",
    build: || {
        json!({
            "type": "object",
            "required": ["key_id", "missing", "overridden", "may_become_current"],
            "properties": {
                "key_id": {"type": "integer"},
                "missing": {"type": "array", "items": {"type": "string", "format": "uuid"}},
                "overridden": {"type": "boolean"},
                "may_become_current": {"type": "boolean"}
            }
        })
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange(key_bytes: usize, code: &str) -> Vec<u8> {
        let key = STANDARD.encode(vec![7_u8; key_bytes]);
        json!({"join_code": code, "public_key": key})
            .to_string()
            .into_bytes()
    }

    #[test]
    fn an_exchange_with_a_code_and_a_key_of_the_right_length_is_read() {
        // Arrange
        let body = exchange(RECIPIENT_PUBLIC_KEY_LEN, "code-1");

        // Act
        let read = join_request(&body);

        // Assert
        let (code, key) = read.expect("exchange");
        assert_eq!(code, "code-1");
        assert_eq!(key.0, [7_u8; RECIPIENT_PUBLIC_KEY_LEN]);
    }

    #[test]
    fn an_exchange_with_a_wrong_key_length_an_empty_code_or_extra_members_is_no_exchange() {
        // Arrange
        let long_code = "c".repeat(MAX_JOIN_CODE + 1);
        let cases = [
            exchange(RECIPIENT_PUBLIC_KEY_LEN - 1, "code"),
            exchange(RECIPIENT_PUBLIC_KEY_LEN + 1, "code"),
            exchange(RECIPIENT_PUBLIC_KEY_LEN, ""),
            exchange(RECIPIENT_PUBLIC_KEY_LEN, &long_code),
            br#"{"join_code":"a","public_key":"not base64!","x":1}"#.to_vec(),
            b"not json".to_vec(),
        ];

        // Act
        let read: Vec<bool> = cases
            .iter()
            .map(|body| join_request(body).is_some())
            .collect();

        // Assert
        assert_eq!(read, vec![false; cases.len()]);
    }

    #[test]
    fn key_ids_are_small_integers_and_a_list_over_the_cap_is_refused() {
        // Arrange
        let request_id = CorrelationId::new(Uuid::nil());
        let fine = json!({"key_ids": [1, 2, 32767]});
        let big = json!({"key_ids": [40000]});
        let many = json!({"key_ids": vec![1; MAX_KEY_IDS + 1]});
        let wrong_type = json!({"key_ids": "1"});

        // Act
        let results =
            [&fine, &big, &many, &wrong_type].map(|body| confirm_request(body, request_id));

        // Assert
        assert_eq!(results[0].as_ref().ok(), Some(&vec![1, 2, 32767]));
        assert!(results[1..].iter().all(Result::is_err));
    }
}
