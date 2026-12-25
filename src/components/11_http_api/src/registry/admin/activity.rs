//! The activity log of the admin page (AZ-4845): filters from the query, one `ActivityLog` call, JSON.

use axum::Json;
use axum::extract::State;
use axum::http::Uri;
use axum::response::IntoResponse;
use axum::routing::on;
use contracts::{ActivityEntry, ActivityKind, ActivityParty, ActivityQuery, Actor};
use sc_clock::{Timestamp, parse_rfc3339, rfc3339};
use sc_error::ErrorCode;
use serde_json::{Map, Value, json};

use crate::problem::ApiProblem;
use crate::registry::SchemaRef;
use crate::registry::classes::{AuthClass, BodyClass, HttpMethod};
use crate::registry::request::{
    Answer, Services, User, query_number, query_text, query_uuid, query_value, refused, services,
};
use crate::registry::spec::{Param, ParamType, RouteDef, RouteSpec};

const LIST: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    "/api/v1/admin/activity",
    "ActivityLog::page",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("What happened on the server, newest first; `kind` is security, sharing, admin or server, `from` and `to` are RFC 3339 times, `before` is the `next` of the page before")
.params(&[
    Param::query("person", ParamType::Uuid),
    Param::query("kind", ParamType::String),
    Param::query("from", ParamType::String),
    Param::query("to", ParamType::String),
    Param::query("before", ParamType::Integer),
])
.errors(&[ErrorCode::InvalidRequest])
.response(ACTIVITY);

const ACTIVITY: SchemaRef = SchemaRef {
    name: "AdminActivity",
    build: || {
        let party = |description: &str| {
            json!({
                "type": ["object", "null"],
                "description": description,
                "required": ["id", "name"],
                "properties": {
                    "id": {"type": "string", "format": "uuid"},
                    "name": {"type": ["string", "null"], "description": "null once the account is gone."}
                }
            })
        };
        json!({
            "type": "object",
            "required": ["items", "next"],
            "properties": {
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "at", "event", "by", "about", "member", "codes", "count", "address"],
                        "properties": {
                            "id": {"type": "integer"},
                            "at": {"type": "string", "description": "RFC 3339 UTC"},
                            "event": {"type": "string", "description": "The recorded kind, such as sign_in; new ones may appear."},
                            "by": party("Who did it; null for a visitor, the server and its operator."),
                            "about": party("The person or team it is about, when that is somebody else; the same as `by` when a person leaves a share."),
                            "member": party("The person put into or taken out of the team it is about."),
                            "codes": {
                                "type": "object",
                                "additionalProperties": {"type": "string"},
                                "description": "Codes such as action, role, reason, origin, scope and limit; new ones may appear."
                            },
                            "count": {"type": ["integer", "null"]},
                            "address": {"type": ["string", "null"], "description": "Only of a limit that was hit."}
                        }
                    }
                },
                "next": {"type": ["integer", "null"], "description": "`before` of the next page; null on the last one."}
            }
        })
    },
};

pub(super) fn routes() -> Vec<RouteDef> {
    vec![RouteDef::new(LIST, |context, filter| {
        on(filter, list).with_state(services(context))
    })]
}

async fn list(State(services): State<Services>, user: User, uri: Uri) -> Answer {
    let query = ActivityQuery {
        person: query_uuid(&uri, "person", user.request_id)?,
        kind: kind(&uri, &user)?,
        from: time(&uri, "from", &user)?,
        to: time(&uri, "to", &user)?,
        before: query_number(&uri, "before", user.request_id)?,
    };
    let page = services
        .activity
        .page(&Actor::Admin(user.principal.clone()), query)
        .await
        .map_err(refused(user.request_id))?;
    let items: Vec<Value> = page.items.iter().map(item).collect();
    Ok(Json(json!({"items": items, "next": page.next})).into_response())
}

fn kind(uri: &Uri, user: &User) -> Result<Option<ActivityKind>, ApiProblem> {
    match query_value(uri, "kind") {
        None => Ok(None),
        Some("security") => Ok(Some(ActivityKind::Security)),
        Some("sharing") => Ok(Some(ActivityKind::Sharing)),
        Some("admin") => Ok(Some(ActivityKind::Admin)),
        Some("server") => Ok(Some(ActivityKind::Server)),
        Some(_) => Err(ApiProblem::validation("kind", "malformed", user.request_id)),
    }
}

fn time(uri: &Uri, name: &'static str, user: &User) -> Result<Option<Timestamp>, ApiProblem> {
    query_text(uri, name, user.request_id)?
        .map(|text| {
            parse_rfc3339(&text)
                .ok_or_else(|| ApiProblem::validation(name, "malformed", user.request_id))
        })
        .transpose()
}

fn item(entry: &ActivityEntry) -> Value {
    let party = |party: &Option<ActivityParty>| {
        party
            .as_ref()
            .map(|party| json!({"id": party.id, "name": party.name}))
    };
    let codes: Map<String, Value> = entry
        .codes
        .iter()
        .map(|(key, code)| (key.clone(), Value::from(code.as_str())))
        .collect();
    json!({
        "id": entry.id,
        "at": rfc3339(entry.at),
        "event": entry.event,
        "by": party(&entry.by),
        "about": party(&entry.about),
        "member": party(&entry.member),
        "codes": codes,
        "count": entry.count,
        "address": entry.address.map(|address| address.to_string()),
    })
}
