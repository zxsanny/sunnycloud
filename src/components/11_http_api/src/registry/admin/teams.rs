//! Teams on the admin page (`TeamAdmin`, ADR-022, AZ-4736): a team's folder is shared with its people, so what
//! they may do with its files is answered by the user-share routes.

use axum::Json;
use axum::body::Body;
use axum::extract::{RawPathParams, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::on;
use contracts::{Actor, TeamView};
use sc_clock::rfc3339;
use sc_error::ErrorCode;
use serde_json::{Value, json};

use crate::json_body::{self, malformed, required, text};
use crate::registry::SchemaRef;
use crate::registry::classes::{AuthClass, BodyClass, HttpMethod};
use crate::registry::request::{Answer, BODY_LIMIT, Services, User, refused, services, uuid_param};
use crate::registry::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};
use crate::registry::user_shares::wire::{grant_request, joined_schema, member_list, role_schema};

const TEAMS: &str = "/api/v1/admin/teams";
const TEAM: &str = "/api/v1/admin/teams/{id}";
const TEAM_MEMBER: &str = "/api/v1/admin/teams/{id}/members/{member_id}";

const ID: Param = Param::id(ParamLocation::Path, "id", ParamType::Uuid);
const TEAM_PARAMS: &[Param] = &[ID];
const MEMBER_PARAMS: &[Param] = &[
    ID,
    Param::id(ParamLocation::Path, "member_id", ParamType::Uuid),
];
const CHANGE_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::NotFound];

fn actor(user: &User) -> Actor {
    Actor::Admin(user.principal.clone())
}

fn team(view: &TeamView) -> Value {
    json!({
        "id": view.id,
        "name": view.name,
        "folder_id": view.folder_id,
        "created_at": rfc3339(view.created_at),
        "members": member_list(&view.members)["items"],
    })
}

/// `{name}`.
fn name_request(body: &Value) -> Option<String> {
    let members = json_body::object(body, &["name"])?;
    required(members, "name", text)
}

async fn list(State(services): State<Services>, user: User) -> Answer {
    let teams = services
        .teams
        .teams(&actor(&user))
        .await
        .map_err(refused(user.request_id))?;
    let items: Vec<Value> = teams.iter().map(team).collect();
    Ok(Json(json!({"items": items})).into_response())
}

async fn create(State(services): State<Services>, user: User, body: Body) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let name = name_request(&body).ok_or_else(|| malformed(user.request_id))?;
    let created = services
        .teams
        .create_team(&actor(&user), &name)
        .await
        .map_err(refused(user.request_id))?;
    Ok((StatusCode::CREATED, Json(team(&created))).into_response())
}

async fn rename(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let name = name_request(&body).ok_or_else(|| malformed(user.request_id))?;
    services
        .teams
        .rename_team(&actor(&user), id, &name)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn delete(State(services): State<Services>, user: User, params: RawPathParams) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    services
        .teams
        .delete_team(&actor(&user), id)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn set_member(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    let member = uuid_param(&params, "member_id", user.request_id)?;
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let role = grant_request(&body).ok_or_else(|| malformed(user.request_id))?;
    services
        .teams
        .set_member(&actor(&user), id, member, role)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn remove_member(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    let member = uuid_param(&params, "member_id", user.request_id)?;
    services
        .teams
        .remove_member(&actor(&user), id, member)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

fn team_schema() -> Value {
    json!({
        "type": "object",
        "required": ["id", "name", "folder_id", "created_at", "members"],
        "properties": {
            "id": {"type": "string", "format": "uuid"},
            "name": {"type": "string"},
            "folder_id": {"type": ["string", "null"], "format": "uuid", "description": "The team's folder, shared with its people; null only when it could not be made."},
            "created_at": {"type": "string", "format": "date-time"},
            "members": {"type": "array", "items": {
                "type": "object",
                "required": ["member_id", "name", "joined_at", "role", "created_at"],
                "properties": {
                    "member_id": {"type": "string", "format": "uuid"},
                    "name": {"type": "string"},
                    "joined_at": joined_schema(),
                    "role": role_schema(),
                    "created_at": {"type": "string", "format": "date-time"}
                }
            }}
        }
    })
}

const TEAM_SCHEMA: SchemaRef = SchemaRef {
    name: "AdminTeam",
    build: team_schema,
};

const TEAM_LIST: SchemaRef = SchemaRef {
    name: "AdminTeamList",
    build: || {
        json!({
            "type": "object",
            "required": ["items"],
            "properties": {"items": {"type": "array", "items": team_schema()}}
        })
    },
};

const NAME_REQUEST: SchemaRef = SchemaRef {
    name: "AdminTeamName",
    build: || {
        json!({
            "type": "object",
            "required": ["name"],
            "additionalProperties": false,
            "properties": {"name": {"type": "string", "description": "1 to 100 characters, no slash; also the name of the team's folder."}}
        })
    },
};

const MEMBER_REQUEST: SchemaRef = SchemaRef {
    name: "AdminTeamMember",
    build: || {
        json!({
            "type": "object",
            "required": ["role"],
            "additionalProperties": false,
            "properties": {"role": role_schema()}
        })
    },
};

const LIST: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    TEAMS,
    "TeamAdmin::teams",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("The teams, by name, each with its people")
.response(TEAM_LIST);

const CREATE: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    TEAMS,
    "TeamAdmin::create_team",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Create a team and its folder")
.errors(&[ErrorCode::InvalidRequest])
.request(NAME_REQUEST)
.response(TEAM_SCHEMA)
.success(201);

const RENAME: RouteSpec = RouteSpec::new(
    HttpMethod::Patch,
    TEAM,
    "TeamAdmin::rename_team",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Rename a team and its folder")
.params(TEAM_PARAMS)
.errors(CHANGE_ERRORS)
.request(NAME_REQUEST)
.success(204);

const DELETE: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    TEAM,
    "TeamAdmin::delete_team",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Delete a team and its files, as an account is deleted")
.params(TEAM_PARAMS)
.errors(CHANGE_ERRORS)
.success(204);

const SET_MEMBER: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    TEAM_MEMBER,
    "TeamAdmin::set_member",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Add a person to a team, or change what they may do")
.params(MEMBER_PARAMS)
.errors(CHANGE_ERRORS)
.request(MEMBER_REQUEST)
.success(204);

const REMOVE_MEMBER: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    TEAM_MEMBER,
    "TeamAdmin::remove_member",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Take a person out of a team; 204 also when they were not in it")
.params(MEMBER_PARAMS)
.errors(CHANGE_ERRORS)
.success(204);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(LIST, |context, filter| {
            on(filter, list).with_state(services(context))
        }),
        RouteDef::new(CREATE, |context, filter| {
            on(filter, create).with_state(services(context))
        }),
        RouteDef::new(RENAME, |context, filter| {
            on(filter, rename).with_state(services(context))
        }),
        RouteDef::new(DELETE, |context, filter| {
            on(filter, delete).with_state(services(context))
        }),
        RouteDef::new(SET_MEMBER, |context, filter| {
            on(filter, set_member).with_state(services(context))
        }),
        RouteDef::new(REMOVE_MEMBER, |context, filter| {
            on(filter, remove_member).with_state(services(context))
        }),
    ]
}
