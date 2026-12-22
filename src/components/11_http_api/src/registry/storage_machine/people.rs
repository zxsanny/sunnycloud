//! A person's own computers and the administrator's view of all of them.

use axum::Json;
use axum::body::Body;
use axum::extract::{RawPathParams, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use contracts::Actor;

use super::wire;
use crate::json_body::{self, malformed};
use crate::registry::request::{Answer, BODY_LIMIT, Services, User, refused, uuid_param};

fn actor(user: &User) -> Actor {
    Actor::Admin(user.principal.clone())
}

pub(super) async fn add(State(services): State<Services>, user: User, body: Body) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let name = wire::add_request(&body).ok_or_else(|| malformed(user.request_id))?;
    let added = services
        .storage_machines
        .lending
        .add(&user.principal, &name)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::added(&added)).into_response())
}

pub(super) async fn own(State(services): State<Services>, user: User) -> Answer {
    let own = services
        .storage_machines
        .lending
        .own(&user.principal)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::own_list(&own)).into_response())
}

pub(super) async fn remove_own(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    services
        .storage_machines
        .lending
        .remove_own(&user.principal, id)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn all(State(services): State<Services>, user: User) -> Answer {
    let (ports, actor) = (&services.storage_machines, actor(&user));
    let machines = ports
        .lending
        .all(&actor)
        .await
        .map_err(refused(user.request_id))?;
    let may_lend = ports
        .lending
        .allowed(&actor)
        .await
        .map_err(refused(user.request_id))?;
    let stopped_at = ports
        .erase_stop
        .stopped_at(&actor)
        .await
        .map_err(refused(user.request_id))?;
    let pool = ports
        .lending
        .pool(&actor)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::all_list(&machines, &may_lend, stopped_at, pool)).into_response())
}

pub(super) async fn remove(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    services
        .storage_machines
        .lending
        .remove(&actor(&user), id)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn allow(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let person = uuid_param(&params, "id", user.request_id)?;
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let may_lend = wire::permission(&body).ok_or_else(|| malformed(user.request_id))?;
    services
        .storage_machines
        .lending
        .allow(&actor(&user), person, may_lend)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn release(State(services): State<Services>, user: User, body: Body) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    wire::nothing(&body).ok_or_else(|| malformed(user.request_id))?;
    services
        .storage_machines
        .erase_stop
        .release(&actor(&user))
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
