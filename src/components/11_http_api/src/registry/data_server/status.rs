//! The status routes of AZ-4520: a data server reports its own status (`PUT`, the id from its token, never from the
//! body), and an administrator reads every enrolled data server's. Ids and counts only. An alarm code this release
//! does not know is passed over: a data server on a newer release is shown with `release_differs` anyway.

use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use contracts::{ActiveAlarm, AlarmCode, CopyStatusItem};
use sc_clock::rfc3339;
use serde_json::{Map, Value, json};

use super::hub::{Caller, Hub, Operator};
use crate::json_body::{self, malformed};
use crate::registry::SchemaRef;
use crate::registry::request::{Answer, BODY_LIMIT, refused};

const REPORT_MEMBERS: &[&str] = &[
    "files_missing",
    "bytes_missing",
    "waiting_for_key",
    "database_lag_seconds",
    "space_used",
    "space_limit",
    "as_of",
    "release",
    "alarms",
];
/// More alarms than there are codes is not a report.
const MAX_ALARMS: usize = 32;

pub(super) async fn report(State(hub): State<Arc<Hub>>, caller: Caller, body: Body) -> Answer {
    let id = caller.request_id;
    let body = json_body::read(body, BODY_LIMIT, id).await?;
    let mut report = report_request(&body).ok_or_else(|| malformed(id))?;
    report.data_server_id = caller.data_server_id;
    hub.ports(id)?
        .status_board
        .report(caller.data_server_id, &report)
        .await
        .map_err(refused(id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn site(State(hub): State<Arc<Hub>>, operator: Operator) -> Answer {
    let items = hub
        .ports(operator.request_id)?
        .status_board
        .site(&operator.actor)
        .await
        .map_err(refused(operator.request_id))?;
    Ok(Json(site_answer(&items)).into_response())
}

fn count(value: &Value) -> Option<u64> {
    value.as_u64()
}

/// The body of a report; `None` for any member of the wrong shape.
fn report_request(body: &Value) -> Option<CopyStatusItem> {
    let members = json_body::object(body, REPORT_MEMBERS)?;
    let alarms = members.get("alarms")?.as_array()?;
    if alarms.len() > MAX_ALARMS {
        return None;
    }
    let mut kept = Vec::new();
    for alarm in alarms {
        if let Some(alarm) = alarm_request(alarm)? {
            kept.push(alarm);
        }
    }
    Some(CopyStatusItem {
        data_server_id: uuid::Uuid::nil(),
        files_missing: json_body::optional(members, "files_missing", count)?,
        bytes_missing: json_body::optional(members, "bytes_missing", count)?,
        waiting_for_key: json_body::optional(members, "waiting_for_key", count)?,
        database_lag_seconds: json_body::optional(members, "database_lag_seconds", count)?,
        space_used: json_body::optional(members, "space_used", count)?,
        space_limit: json_body::optional(members, "space_limit", count)?,
        last_contact_at: None,
        as_of: json_body::optional(members, "as_of", json_body::timestamp)?,
        release: json_body::optional(members, "release", json_body::text)?,
        alarms: kept,
    })
}

/// `Some(None)` for a well-formed alarm whose code this release does not know.
fn alarm_request(value: &Value) -> Option<Option<ActiveAlarm>> {
    let members: &Map<String, Value> = json_body::object(value, &["code", "since", "count"])?;
    let code = json_body::required(members, "code", json_body::text)?;
    let since = json_body::required(members, "since", json_body::timestamp)?;
    let count = json_body::required(members, "count", count)?;
    Some(AlarmCode::from_name(&code).map(|code| ActiveAlarm { code, since, count }))
}

fn site_answer(items: &[CopyStatusItem]) -> Value {
    let items: Vec<Value> = items
        .iter()
        .map(|item| {
            let alarms: Vec<Value> = item
                .alarms
                .iter()
                .map(|alarm| {
                    json!({
                        "code": alarm.code.name(),
                        "since": rfc3339(alarm.since),
                        "count": alarm.count,
                        "advice": alarm.code.advice(),
                    })
                })
                .collect();
            json!({
                "data_server_id": item.data_server_id,
                "files_missing": item.files_missing,
                "bytes_missing": item.bytes_missing,
                "waiting_for_key": item.waiting_for_key,
                "database_lag_seconds": item.database_lag_seconds,
                "space_used": item.space_used,
                "space_limit": item.space_limit,
                "last_contact_at": item.last_contact_at.map(rfc3339),
                "as_of": item.as_of.map(rfc3339),
                "release": item.release,
                "alarms": alarms,
            })
        })
        .collect();
    json!({"items": items})
}

const COUNT: fn() -> Value = || json!({"type": ["integer", "null"], "minimum": 0});

pub(super) const REPORT: SchemaRef = SchemaRef {
    name: "DataServerStatusReport",
    build: || {
        json!({
            "type": "object",
            "required": ["alarms"],
            "additionalProperties": false,
            "properties": {
                "files_missing": COUNT(),
                "bytes_missing": COUNT(),
                "waiting_for_key": COUNT(),
                "database_lag_seconds": COUNT(),
                "space_used": COUNT(),
                "space_limit": COUNT(),
                "as_of": {"type": ["string", "null"]},
                "release": {"type": ["string", "null"]},
                "alarms": {
                    "type": "array",
                    "maxItems": MAX_ALARMS,
                    "items": {
                        "type": "object",
                        "required": ["code", "since", "count"],
                        "additionalProperties": false,
                        "properties": {
                            "code": {"type": "string"},
                            "since": {"type": "string"},
                            "count": {"type": "integer", "minimum": 0}
                        }
                    }
                }
            }
        })
    },
};

pub(super) const SITE: SchemaRef = SchemaRef {
    name: "DataServerSiteStatus",
    build: || {
        json!({
            "type": "object",
            "required": ["items"],
            "properties": {
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["data_server_id", "alarms"],
                        "properties": {
                            "data_server_id": {"type": "string", "format": "uuid"},
                            "files_missing": COUNT(),
                            "bytes_missing": COUNT(),
                            "waiting_for_key": COUNT(),
                            "database_lag_seconds": COUNT(),
                            "space_used": COUNT(),
                            "space_limit": COUNT(),
                            "last_contact_at": {"type": ["string", "null"]},
                            "as_of": {"type": ["string", "null"]},
                            "release": {"type": ["string", "null"]},
                            "alarms": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "required": ["code", "since", "count", "advice"],
                                    "properties": {
                                        "code": {"type": "string"},
                                        "since": {"type": "string"},
                                        "count": {"type": "integer"},
                                        "advice": {"type": "string"}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        })
    },
};
