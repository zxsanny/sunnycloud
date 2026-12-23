//! Bind, call, map. Session-only auth has already run, so the account is the principal's.

use axum::Json;
use axum::body::Body;
use axum::extract::{RawPathParams, State};
use axum::http::{StatusCode, Uri};
use axum::response::IntoResponse;

use super::wire;
use crate::json_body::{self, malformed};
use crate::problem::ApiProblem;
use crate::registry::request::{
    Answer, BODY_LIMIT, Services, User, query_text, refused, uuid_param,
};

const NAME: &str = "name";
const NODE_ID: &str = "id";
const MEMBER_ID: &str = "member_id";
const SHARE_ID: &str = "share_id";

pub(super) async fn find(State(services): State<Services>, user: User, uri: Uri) -> Answer {
    let name = query_text(&uri, NAME, user.request_id)?.unwrap_or_default();
    // PostgreSQL text holds no NUL, so the lookup would fail instead of finding no one.
    if name.contains('\0') {
        return Err(ApiProblem::validation(NAME, "malformed", user.request_id));
    }
    let people = services
        .people
        .find(user.account, &name)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::person_list(&people)).into_response())
}

pub(super) async fn list(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let node = uuid_param(&params, NODE_ID, user.request_id)?;
    let members = services
        .user_shares
        .list(user.account, node)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::member_list(&members)).into_response())
}

pub(super) async fn grant(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let node = uuid_param(&params, NODE_ID, user.request_id)?;
    let member = uuid_param(&params, MEMBER_ID, user.request_id)?;
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let role = wire::grant_request(&body).ok_or_else(|| malformed(user.request_id))?;
    let email = services
        .user_shares
        .grant(user.account, node, member, role)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::granted(email)).into_response())
}

pub(super) async fn end(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let node = uuid_param(&params, NODE_ID, user.request_id)?;
    let member = uuid_param(&params, MEMBER_ID, user.request_id)?;
    services
        .user_shares
        .end(user.account, node, member)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn received(State(services): State<Services>, user: User) -> Answer {
    let shares = services
        .user_shares
        .received(user.account)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::received_list(&shares)).into_response())
}

pub(super) async fn leave(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let share = uuid_param(&params, SHARE_ID, user.request_id)?;
    services
        .user_shares
        .leave(user.account, share)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
