//! The admin data server handlers: bind, one port call acting as the signed-in admin, map. The data server a path
//! names is the thing acted on; the actor is always the principal.

use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{RawPathParams, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use sc_error::CorrelationId;

use super::handlers::integer_param;
use super::hub::{Hub, Operator};
use super::wire;
use crate::json_body::{self, malformed};
use crate::problem::ApiProblem;
use crate::registry::request::{Answer, BODY_LIMIT, refused, uuid_param};

pub(super) async fn add(State(hub): State<Arc<Hub>>, operator: Operator, body: Body) -> Answer {
    let id = operator.request_id;
    let body = json_body::read(body, BODY_LIMIT, id).await?;
    let name = wire::add_request(&body).ok_or_else(|| malformed(id))?;
    let added = hub
        .ports(id)?
        .enrolment
        .add(&operator.actor, &name)
        .await
        .map_err(refused(id))?;
    Ok(Json(wire::added(&added)).into_response())
}

pub(super) async fn list(State(hub): State<Arc<Hub>>, operator: Operator) -> Answer {
    let servers = hub
        .ports(operator.request_id)?
        .enrolment
        .list(&operator.actor)
        .await
        .map_err(refused(operator.request_id))?;
    Ok(Json(wire::data_server_list(&servers)).into_response())
}

pub(super) async fn rotate(
    State(hub): State<Arc<Hub>>,
    operator: Operator,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let id = operator.request_id;
    let target = uuid_param(&params, "id", id)?;
    empty_body(body, id).await?;
    hub.ports(id)?
        .enrolment
        .rotate(&operator.actor, target)
        .await
        .map_err(refused(id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn revoke(
    State(hub): State<Arc<Hub>>,
    operator: Operator,
    params: RawPathParams,
) -> Answer {
    let id = operator.request_id;
    let target = uuid_param(&params, "id", id)?;
    hub.ports(id)?
        .enrolment
        .revoke(&operator.actor, target)
        .await
        .map_err(refused(id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn gate(
    State(hub): State<Arc<Hub>>,
    operator: Operator,
    params: RawPathParams,
) -> Answer {
    let id = operator.request_id;
    let key_id = key_param(&params, &operator)?;
    let gate = hub
        .ports(id)?
        .key_delivery
        .gate(key_id)
        .await
        .map_err(refused(id))?;
    Ok(Json(wire::gate(&gate)).into_response())
}

pub(super) async fn newest_gate(State(hub): State<Arc<Hub>>, operator: Operator) -> Answer {
    let id = operator.request_id;
    let gate = hub
        .ports(id)?
        .key_delivery
        .newest_gate()
        .await
        .map_err(refused(id))?;
    Ok(Json(wire::gate(&gate)).into_response())
}

pub(super) async fn override_gate(
    State(hub): State<Arc<Hub>>,
    operator: Operator,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let id = operator.request_id;
    let key_id = key_param(&params, &operator)?;
    empty_body(body, id).await?;
    let gate = hub
        .ports(id)?
        .key_delivery
        .override_gate(&operator.actor, key_id)
        .await
        .map_err(refused(id))?;
    Ok(Json(wire::gate(&gate)).into_response())
}

/// The body of an action with nothing to say: an empty JSON object.
async fn empty_body(body: Body, request_id: CorrelationId) -> Result<(), ApiProblem> {
    let body = json_body::read(body, BODY_LIMIT, request_id).await?;
    if wire::no_members(&body) {
        Ok(())
    } else {
        Err(malformed(request_id))
    }
}

/// The `{key}` of a master key route: a key id, which fits 16 bits.
fn key_param(params: &RawPathParams, operator: &Operator) -> Result<i16, ApiProblem> {
    integer_param::<i16>(params, "key", operator.request_id)
}
