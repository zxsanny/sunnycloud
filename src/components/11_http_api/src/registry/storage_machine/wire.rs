//! The JSON of the lent computer routes. Question keys and answers travel as standard base64. Only the join exchange
//! and the answer that adds a computer carry a secret.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use contracts::{
    AddedStorageMachine, CopyAnswer, JoinedStorageMachine, LentFile, LentPool, LentSpace, LentWork,
    OwnLending, StorageMachineState, StorageMachineView,
};
use sc_clock::{Timestamp, rfc3339};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::json_body;
use crate::registry::SchemaRef;

/// The longest join code the exchange reads.
const MAX_JOIN_CODE: usize = 256;

pub(super) fn join_request(bytes: &[u8]) -> Option<String> {
    let body: Value = serde_json::from_slice(bytes).ok()?;
    let members = json_body::object(&body, &["join_code"])?;
    json_body::required(members, "join_code", json_body::text)
        .filter(|code| !code.is_empty() && code.len() <= MAX_JOIN_CODE)
}

pub(super) fn joined(joined: &JoinedStorageMachine) -> Value {
    json!({"storage_machine_id": joined.id, "token": joined.token.expose()})
}

pub(super) fn space_report(body: &Value) -> Option<LentSpace> {
    let [limit, used, free] = json_body::fields(body, ["limit_bytes", "used_bytes", "free_bytes"])?;
    Some(LentSpace {
        limit: limit.as_u64()?,
        used: used.as_u64()?,
        free: free.as_u64()?,
    })
}

fn files(files: &[LentFile]) -> Vec<Value> {
    files
        .iter()
        .map(|file| json!({"blob_id": file.blob_id, "stored_len": file.stored_len}))
        .collect()
}

pub(super) fn work(work: &LentWork) -> Value {
    match work {
        LentWork::EraseEverything => json!({
            "erase_everything": true, "erase": [], "fetch": [], "questions": [], "offer": [],
        }),
        LentWork::Some {
            erase,
            fetch,
            questions,
            offer,
        } => {
            let questions: Vec<Value> = questions
                .iter()
                .map(|question| {
                    json!({
                        "id": question.id,
                        "blob_id": question.blob_id,
                        "key": STANDARD.encode(question.key),
                    })
                })
                .collect();
            json!({
                "erase_everything": false,
                "erase": erase,
                "fetch": files(fetch),
                "questions": questions,
                "offer": files(offer),
            })
        }
    }
}

/// The one list `name` of a report; the port caps its length.
fn list<T>(body: &Value, name: &str, item: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    let [items] = json_body::fields(body, [name])?;
    items.as_array()?.iter().map(item).collect()
}

pub(super) fn held_report(body: &Value) -> Option<Vec<LentFile>> {
    list(body, "files", |file| {
        let [blob_id, stored_len] = json_body::fields(file, ["blob_id", "stored_len"])?;
        Some(LentFile {
            blob_id: json_body::uuid(blob_id)?,
            stored_len: stored_len.as_u64()?,
        })
    })
}

pub(super) fn blob_ids(body: &Value) -> Option<Vec<Uuid>> {
    list(body, "blob_ids", json_body::uuid)
}

pub(super) fn answer_report(body: &Value) -> Option<Vec<CopyAnswer>> {
    list(body, "answers", |answer| {
        let [question_id, digest] = json_body::fields(answer, ["question_id", "digest"])?;
        Some(CopyAnswer {
            question_id: json_body::uuid(question_id)?,
            digest: STANDARD.decode(digest.as_str()?).ok()?.try_into().ok()?,
        })
    })
}

/// The body of an action with nothing to say: an empty object.
pub(super) fn nothing(body: &Value) -> Option<()> {
    json_body::object(body, &[]).map(drop)
}

pub(super) fn add_request(body: &Value) -> Option<String> {
    let members = json_body::object(body, &["name"])?;
    json_body::required(members, "name", json_body::text)
}

pub(super) fn permission(body: &Value) -> Option<bool> {
    let [may_lend] = json_body::fields(body, ["may_lend"])?;
    may_lend.as_bool()
}

pub(super) fn added(added: &AddedStorageMachine) -> Value {
    json!({
        "id": added.id,
        "join_code": added.join_code.expose(),
        "join_code_expires_at": rfc3339(added.join_code_expires_at),
    })
}

fn view(machine: &StorageMachineView) -> Value {
    let state = match machine.state {
        StorageMachineState::WaitingForJoin => "waiting_for_join",
        StorageMachineState::Joined => "joined",
        StorageMachineState::Removed => "removed",
    };
    json!({
        "id": machine.id,
        "account_id": machine.account_id,
        "name": machine.name,
        "state": state,
        "added_at": rfc3339(machine.added_at),
        "joined_at": machine.joined_at.map(rfc3339),
        "removed_at": machine.removed_at.map(rfc3339),
        "last_contact_at": machine.last_contact_at.map(rfc3339),
        "needs_new_join": machine.needs_new_join,
        "limit_bytes": machine.space.map(|space| space.limit),
        "used_bytes": machine.space.map(|space| space.used),
        "free_bytes": machine.space.map(|space| space.free),
        "files": machine.copies.files,
        "proven_files": machine.copies.proven_files,
        "proven_bytes": machine.copies.proven_bytes,
        "giving_back": machine.copies.giving_back,
    })
}

pub(super) fn own_list(own: &OwnLending) -> Value {
    json!({
        "may_lend": own.may_lend,
        "items": own.machines.iter().map(view).collect::<Vec<_>>(),
    })
}

pub(super) fn all_list(
    machines: &[StorageMachineView],
    may_lend: &[Uuid],
    erasing_stopped_at: Option<Timestamp>,
    pool: LentPool,
) -> Value {
    json!({
        "added_bytes": pool.added_bytes,
        "moved_files": pool.moved_files,
        "moved_bytes": pool.moved_bytes,
        "items": machines.iter().map(view).collect::<Vec<_>>(),
        "may_lend": may_lend,
        "erasing_stopped_at": erasing_stopped_at.map(rfc3339),
    })
}

fn uuids() -> Value {
    json!({"type": "array", "items": {"type": "string", "format": "uuid"}})
}

fn file_items() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "required": ["blob_id", "stored_len"],
            "properties": {
                "blob_id": {"type": "string", "format": "uuid"},
                "stored_len": {"type": "integer", "minimum": 0}
            }
        }
    })
}

fn machine_items() -> Value {
    let time = json!({"type": ["string", "null"], "format": "date-time"});
    let bytes = json!({"type": ["integer", "null"], "minimum": 0});
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "required": [
                "id", "account_id", "name", "state", "added_at", "joined_at", "removed_at", "last_contact_at",
                "needs_new_join", "limit_bytes", "used_bytes", "free_bytes", "files", "proven_files", "proven_bytes",
                "giving_back"
            ],
            "properties": {
                "id": {"type": "string", "format": "uuid"},
                "account_id": {"type": "string", "format": "uuid", "description": "The person who lends the computer."},
                "name": {"type": "string"},
                "state": {"type": "string", "enum": ["waiting_for_join", "joined", "removed"]},
                "added_at": {"type": "string", "format": "date-time"},
                "joined_at": time,
                "removed_at": time,
                "last_contact_at": time,
                "needs_new_join": {"type": "boolean", "description": "Joined before a restore of the server's database: it must join again."},
                "limit_bytes": bytes,
                "used_bytes": bytes,
                "free_bytes": bytes,
                "files": {"type": "integer", "minimum": 0, "description": "The files that have or get a copy there."},
                "proven_files": {"type": "integer", "minimum": 0, "description": "Those whose copy the computer has proven."},
                "proven_bytes": {"type": "integer", "minimum": 0},
                "giving_back": {"type": "integer", "minimum": 0, "description": "Files it sends back to the server; a removed computer erases everything after that."}
            }
        }
    })
}

pub(super) const JOIN_REQUEST: SchemaRef = SchemaRef {
    name: "StorageMachineJoinRequest",
    build: || {
        json!({
            "type": "object",
            "required": ["join_code"],
            "additionalProperties": false,
            "properties": {"join_code": {"type": "string", "description": "The one-time code the Account page showed."}}
        })
    },
};

pub(super) const JOINED: SchemaRef = SchemaRef {
    name: "StorageMachineJoined",
    build: || {
        json!({
            "type": "object",
            "required": ["storage_machine_id", "token"],
            "properties": {
                "storage_machine_id": {"type": "string", "format": "uuid"},
                "token": {"type": "string", "description": "The computer's own bearer token; shown once."}
            }
        })
    },
};

pub(super) const SPACE_REPORT: SchemaRef = SchemaRef {
    name: "StorageMachineSpaceReport",
    build: || {
        json!({
            "type": "object",
            "required": ["limit_bytes", "used_bytes", "free_bytes"],
            "additionalProperties": false,
            "properties": {
                "limit_bytes": {"type": "integer", "minimum": 0, "description": "The most the copies may take."},
                "used_bytes": {"type": "integer", "minimum": 0},
                "free_bytes": {"type": "integer", "minimum": 0, "description": "What the disk can still take before the free space its owner keeps."}
            }
        })
    },
};

pub(super) const WORK: SchemaRef = SchemaRef {
    name: "StorageMachineWork",
    build: || {
        json!({
            "type": "object",
            "required": ["erase_everything", "erase", "fetch", "questions", "offer"],
            "properties": {
                "erase_everything": {"type": "boolean", "description": "The computer was removed: every copy goes."},
                "erase": uuids(),
                "fetch": file_items(),
                "questions": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "blob_id", "key"],
                        "properties": {
                            "id": {"type": "string", "format": "uuid"},
                            "blob_id": {"type": "string", "format": "uuid"},
                            "key": {"type": "string", "description": "32 bytes, standard base64: the answer is HMAC-SHA-256 under it over the whole stored file."}
                        }
                    }
                },
                "offer": file_items()
            }
        })
    },
};

pub(super) const HELD_REPORT: SchemaRef = SchemaRef {
    name: "StorageMachineHeldCopies",
    build: || {
        json!({
            "type": "object",
            "required": ["files"],
            "additionalProperties": false,
            "properties": {"files": file_items()}
        })
    },
};

pub(super) const BLOB_IDS: SchemaRef = SchemaRef {
    name: "StorageMachineBlobIds",
    build: || {
        json!({
            "type": "object",
            "required": ["blob_ids"],
            "additionalProperties": false,
            "properties": {"blob_ids": uuids()}
        })
    },
};

pub(super) const ANSWER_REPORT: SchemaRef = SchemaRef {
    name: "StorageMachineAnswers",
    build: || {
        json!({
            "type": "object",
            "required": ["answers"],
            "additionalProperties": false,
            "properties": {
                "answers": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["question_id", "digest"],
                        "properties": {
                            "question_id": {"type": "string", "format": "uuid"},
                            "digest": {"type": "string", "description": "32 bytes, standard base64."}
                        }
                    }
                }
            }
        })
    },
};

pub(super) const NOTHING: SchemaRef = crate::registry::data_server::NO_MEMBERS;

pub(super) const ADD_REQUEST: SchemaRef = SchemaRef {
    name: "AddStorageMachineRequest",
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
    name: "AddedStorageMachine",
    build: || {
        json!({
            "type": "object",
            "required": ["id", "join_code", "join_code_expires_at"],
            "properties": {
                "id": {"type": "string", "format": "uuid"},
                "join_code": {"type": "string", "description": "Works once and is never shown again."},
                "join_code_expires_at": {"type": "string", "format": "date-time"}
            }
        })
    },
};

pub(super) const OWN_LIST: SchemaRef = SchemaRef {
    name: "OwnStorageMachines",
    build: || {
        json!({
            "type": "object",
            "required": ["may_lend", "items"],
            "properties": {
                "may_lend": {"type": "boolean", "description": "Whether the caller may add a computer."},
                "items": machine_items()
            }
        })
    },
};

pub(super) const ALL_LIST: SchemaRef = SchemaRef {
    name: "StorageMachineList",
    build: || {
        json!({
            "type": "object",
            "required": ["items", "may_lend", "erasing_stopped_at", "added_bytes", "moved_files", "moved_bytes"],
            "properties": {
                "added_bytes": {"type": "integer", "minimum": 0, "description": "The room lent computers add to the shared space now."},
                "moved_files": {"type": "integer", "minimum": 0, "description": "Files that lie only on lent computers."},
                "moved_bytes": {"type": "integer", "minimum": 0},
                "items": machine_items(),
                "may_lend": uuids(),
                "erasing_stopped_at": {"type": ["string", "null"], "format": "date-time", "description": "Many files were deleted within a day: their copies are erased only after a release."}
            }
        })
    },
};

pub(super) const PERMISSION: SchemaRef = SchemaRef {
    name: "StorageLendingPermission",
    build: || {
        json!({
            "type": "object",
            "required": ["may_lend"],
            "additionalProperties": false,
            "properties": {"may_lend": {"type": "boolean"}}
        })
    },
};
