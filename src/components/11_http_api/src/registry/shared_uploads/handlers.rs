//! The upload and commit handlers for an item shared with the caller. Each reads its request, then opens the share
//! again, so an ended one answers as a random id does; 03 refuses a member who may only view. A block or staged body
//! goes to 03 as it arrives, and nothing is awaited between a commit and its response (`transfer::commits`).

use axum::Json;
use axum::body::Body;
use axum::extract::{RawPathParams, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use sc_error::ErrorCode;

use crate::json_body::{self, malformed};
use crate::problem::ApiProblem;
use crate::registry::request::{
    Answer, BODY_LIMIT, Services, User, byte_stream, refused, uuid_param,
};
use crate::registry::shared_files::open;
use crate::registry::transfer::{BlockRequest, StagedRequest, UPLOAD_PARAM, wire};

pub(super) async fn start(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let request = wire::start_upload(&body).ok_or_else(|| malformed(user.request_id))?;
    let scope = open(&services, &user, &params).await?;
    let outcome = services
        .shared_uploads
        .start_upload(&scope, request)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::start_outcome(&outcome)).into_response())
}

pub(super) async fn state(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let upload = uuid_param(&params, UPLOAD_PARAM, user.request_id)?;
    let scope = open(&services, &user, &params).await?;
    let state = services
        .shared_uploads
        .get_upload(&scope, upload)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::upload_state(upload, &state)).into_response())
}

pub(super) async fn abort(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let upload = uuid_param(&params, UPLOAD_PARAM, user.request_id)?;
    let scope = open(&services, &user, &params).await?;
    services
        .shared_uploads
        .abort_upload(&scope, upload)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn put_block(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let block = BlockRequest::read(&params, &headers, &body, user.request_id)?;
    let scope = open(&services, &user, &params).await?;
    services
        .shared_uploads
        .put_block(
            &scope,
            block.upload,
            block.index,
            block.hash,
            byte_stream(body),
            block.length,
        )
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn stage_small(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let file = StagedRequest::read(&params, &headers, &body, user.request_id)?;
    let scope = open(&services, &user, &params).await?;
    let staged = services
        .shared_uploads
        .stage_small(&scope, file.key, file.hash, byte_stream(body), file.length)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::staged(&staged)).into_response())
}

pub(super) async fn commit(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let request = wire::commit_upload(&body).ok_or_else(|| malformed(user.request_id))?;
    let scope = open(&services, &user, &params).await?;
    let name = own_name(&services, &user).await?;
    let committed = services
        .shared_uploads
        .commit_upload(&scope, &name, request)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::committed(&committed)).into_response())
}

pub(super) async fn commit_batch(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let request = wire::batch_commit(&body).ok_or_else(|| malformed(user.request_id))?;
    let scope = open(&services, &user, &params).await?;
    let name = own_name(&services, &user).await?;
    let result = services
        .shared_uploads
        .commit_batch(&scope, &name, request)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::batch_result(&result)).into_response())
}

/// The caller's name as the other users see it: the owner finds it in the name of a conflict copy, where a save of
/// their own has the name of the device.
async fn own_name(services: &Services, user: &User) -> Result<String, ApiProblem> {
    let people = services
        .people
        .describe(user.account, &[user.account])
        .await
        .map_err(refused(user.request_id))?;
    people
        .into_iter()
        .next()
        .map(|person| person.name)
        .ok_or_else(|| ApiProblem::code(ErrorCode::NotFound, user.request_id))
}
