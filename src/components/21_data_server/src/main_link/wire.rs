//! The JSON of the data server routes as this end reads and writes it (11's `registry/data_server/wire.rs` and
//! `status.rs` are the other end). A member of another shape is a malformed answer.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use contracts::{
    ActiveAlarm, Confirmed, CopyStatusItem, Enrolled, Holder, PieceOutcome, RepairNeed,
    RepairOutcome, RepairPage, SealedBundle, WantedBlob, WantedPage,
};
use sc_clock::rfc3339;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::credential::presented;

fn text<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str()
}

fn uuid(value: &Value, name: &str) -> Option<Uuid> {
    text(value, name)?.parse().ok()
}

fn next(value: &Value) -> Option<Option<Uuid>> {
    match value.get("next")? {
        Value::Null => Some(None),
        Value::String(text) => text.parse().ok().map(Some),
        _ => None,
    }
}

pub(super) fn join_request(join_code: &str, public_key: &[u8]) -> Value {
    json!({"join_code": join_code, "public_key": STANDARD.encode(public_key)})
}

pub(super) fn enrolled(value: &Value) -> Option<Enrolled> {
    Some(Enrolled {
        id: uuid(value, "data_server_id")?,
        token: presented(text(value, "token")?.to_owned()),
    })
}

pub(super) fn bundle(value: &Value) -> Option<SealedBundle> {
    Some(SealedBundle {
        version: value.get("version")?.as_i64()?,
        sealed: STANDARD.decode(text(value, "sealed")?).ok()?,
    })
}

pub(super) fn readiness(value: &Value) -> Option<super::MainReadiness> {
    Some(super::MainReadiness {
        release: text(value, "release")?.to_owned(),
        newest_key_held: value.get("newest_key_held")?.as_bool()?,
    })
}

pub(super) fn confirm_request(key_ids: &[i16]) -> Value {
    json!({"key_ids": key_ids})
}

pub(super) fn confirmed(value: &Value) -> Option<Confirmed> {
    Some(Confirmed {
        password_live: value.get("password_live")?.as_bool()?,
    })
}

fn holder(value: &Value) -> Option<Holder> {
    match text(value, "kind")? {
        "main" => Some(Holder::Main),
        "data_server" => Some(Holder::DataServer(uuid(value, "id")?)),
        _ => None,
    }
}

pub(super) fn wanted(value: &Value) -> Option<WantedPage> {
    let items = value
        .get("items")?
        .as_array()?
        .iter()
        .map(|item| {
            Some(WantedBlob {
                blob_id: uuid(item, "blob_id")?,
                stored_len: item.get("stored_len")?.as_u64()?,
                master_key_id: i16::try_from(item.get("master_key_id")?.as_i64()?).ok()?,
                holders: item
                    .get("holders")?
                    .as_array()?
                    .iter()
                    .map(holder)
                    .collect::<Option<Vec<_>>>()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(WantedPage {
        items,
        next: next(value)?,
    })
}

pub(super) fn repair_needs(value: &Value) -> Option<RepairPage> {
    let items = value
        .get("items")?
        .as_array()?
        .iter()
        .map(|item| {
            Some(RepairNeed {
                blob_id: uuid(item, "blob_id")?,
                master_key_id: i16::try_from(item.get("master_key_id")?.as_i64()?).ok()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(RepairPage {
        items,
        next: next(value)?,
    })
}

pub(crate) fn piece(value: &Value) -> Option<PieceOutcome> {
    match text(value, "status")? {
        "staged" => Some(PieceOutcome::Staged {
            received: value.get("received")?.as_u64()?,
        }),
        "done" => Some(PieceOutcome::Finished(match text(value, "outcome")? {
            "repaired" => RepairOutcome::Repaired,
            "kept_held" => RepairOutcome::KeptHeld,
            "rejected" => RepairOutcome::Rejected,
            _ => return None,
        })),
        _ => None,
    }
}

fn alarm(alarm: &ActiveAlarm) -> Value {
    json!({"code": alarm.code.name(), "since": rfc3339(alarm.since), "count": alarm.count})
}

/// The report body: never the id (the token names the data server) nor the last contact (the main server's view).
pub(super) fn status_report(item: &CopyStatusItem) -> Value {
    json!({
        "files_missing": item.files_missing,
        "bytes_missing": item.bytes_missing,
        "waiting_for_key": item.waiting_for_key,
        "database_lag_seconds": item.database_lag_seconds,
        "space_used": item.space_used,
        "space_limit": item.space_limit,
        "as_of": item.as_of.map(rfc3339),
        "release": item.release,
        "alarms": item.alarms.iter().map(alarm).collect::<Vec<_>>(),
    })
}
