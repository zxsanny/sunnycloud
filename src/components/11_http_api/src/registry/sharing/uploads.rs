//! Uploads of a visitor through an upload link (ADR-027), in the shapes of the personal routes. Every request opens the
//! link again before anything of its body is read, so a stranger without a live link makes the server hold nothing.
//! The routes lie below the link's own path, where its password grant cookie is sent.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{RawPathParams, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::on;
use axum::{Extension, Json};
use sc_error::ErrorCode;

use super::upload_wire;
use super::visitor::Visitor;
use crate::json_body::{self, malformed};
use crate::registry::classes::{AuthClass, BodyClass, HttpMethod};
use crate::registry::request::{
    Answer, BODY_LIMIT, Services, byte_stream, refused, services, uuid_param,
};
use crate::registry::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};
use crate::registry::transfer::{
    BlockRequest, HASH_HEADER, StagedRequest, UPLOAD_ID, UPLOAD_PARAM, wire,
};
use crate::write_cap::WriteCap;

const UPLOADS: &str = "/api/v1/public-shares/{token}/uploads";
const UPLOAD: &str = "/api/v1/public-shares/{token}/uploads/{upload_id}";
const BLOCK: &str = "/api/v1/public-shares/{token}/uploads/{upload_id}/blocks/{index}";
const STAGED: &str = "/api/v1/public-shares/{token}/staged-uploads/{staged_key}";
const COMMITS: &str = "/api/v1/public-shares/{token}/commits";
const BATCH: &str = "/api/v1/public-shares/{token}/commits:batch";

const TOKEN: Param = Param::id(ParamLocation::Path, "token", ParamType::String);
const START_PARAMS: &[Param] = &[TOKEN];
const UPLOAD_PARAMS: &[Param] = &[TOKEN, UPLOAD_ID];
const BLOCK_PARAMS: &[Param] = &[
    TOKEN,
    UPLOAD_ID,
    Param::path("index", ParamType::Integer),
    HASH_HEADER.required(),
];
const STAGED_PARAMS: &[Param] = &[
    TOKEN,
    Param::id(ParamLocation::Path, "staged_key", ParamType::Uuid),
    HASH_HEADER,
];
const COMMIT_PARAMS: &[Param] = &[
    TOKEN,
    Param::id(ParamLocation::Body, "upload_id", ParamType::Uuid),
];
const BATCH_PARAMS: &[Param] = &[
    TOKEN,
    Param::id(ParamLocation::Body, "staged_key", ParamType::Uuid),
];

const START_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::RateLimited,
    ErrorCode::InvalidName,
    ErrorCode::SizeTooLarge,
    ErrorCode::UploadSessionGone,
    ErrorCode::SessionCapExceeded,
    ErrorCode::UploadLinkFull,
    ErrorCode::CannotReceive,
    ErrorCode::Overloaded,
];
const UPLOAD_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::RateLimited,
    ErrorCode::UploadSessionGone,
];
const ABORT_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::RateLimited,
    ErrorCode::UploadSessionGone,
    ErrorCode::Overloaded,
];
const BLOCK_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::RateLimited,
    ErrorCode::UploadSessionGone,
    ErrorCode::LengthRequired,
    ErrorCode::BlockLengthMismatch,
    ErrorCode::BlockHashMismatch,
    ErrorCode::BlockConflict,
    ErrorCode::Overloaded,
    ErrorCode::CannotReceive,
];
const STAGED_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::RateLimited,
    ErrorCode::UploadSessionGone,
    ErrorCode::StagedCapReached,
    ErrorCode::BlockHashMismatch,
    ErrorCode::BlockLengthMismatch,
    ErrorCode::LengthRequired,
    ErrorCode::Overloaded,
    ErrorCode::UploadLinkFull,
    ErrorCode::CannotReceive,
];
const COMMIT_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::RateLimited,
    ErrorCode::NeedBlocks,
    ErrorCode::BlocklistMismatch,
    ErrorCode::UploadSessionGone,
    ErrorCode::InvalidName,
    ErrorCode::Overloaded,
];
const BATCH_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::RateLimited,
    ErrorCode::BatchTooLarge,
    ErrorCode::CommitIdReused,
    ErrorCode::Overloaded,
];

const fn route(
    method: HttpMethod,
    path: &'static str,
    owner: &'static str,
    body: BodyClass,
) -> RouteSpec {
    RouteSpec::new(method, path, owner, AuthClass::ShareGrant, body)
}

const START: RouteSpec = route(
    HttpMethod::Post,
    UPLOADS,
    "LinkUploads::start_upload",
    BodyClass::Small,
)
.summary("Start or resume a large upload through an upload link")
.params(START_PARAMS)
.errors(START_ERRORS)
.request(upload_wire::START_REQUEST)
.response(upload_wire::START_RESPONSE);

const GET_UPLOAD: RouteSpec = route(
    HttpMethod::Get,
    UPLOAD,
    "LinkUploads::get_upload",
    BodyClass::None,
)
.summary("The blocks an upload through the link still needs")
.params(UPLOAD_PARAMS)
.errors(UPLOAD_ERRORS)
.response(wire::UPLOAD_STATE);

const ABORT_UPLOAD: RouteSpec = route(
    HttpMethod::Delete,
    UPLOAD,
    "LinkUploads::abort_upload",
    BodyClass::None,
)
.summary("Abort an upload through the link and release its reservation")
.params(UPLOAD_PARAMS)
.errors(ABORT_ERRORS)
.success(204);

const PUT_BLOCK: RouteSpec = route(
    HttpMethod::Put,
    BLOCK,
    "LinkUploads::put_block",
    BodyClass::Block,
)
.summary("One block of an upload through the link, as on the personal route")
.params(BLOCK_PARAMS)
.errors(BLOCK_ERRORS)
.success(204);

const STAGE_SMALL: RouteSpec = route(
    HttpMethod::Put,
    STAGED,
    "LinkUploads::stage_small",
    BodyClass::Staged,
)
.summary("A whole small file for the link's folder in one request; idempotent by its key")
.params(STAGED_PARAMS)
.errors(STAGED_ERRORS)
.response(wire::STAGED);

const COMMIT: RouteSpec = route(
    HttpMethod::Post,
    COMMITS,
    "LinkUploads::commit_upload",
    BodyClass::Finish,
)
.summary("Finish one upload; the file is added under its name or a free one, and the answer says only that it was received")
.params(COMMIT_PARAMS)
.errors(COMMIT_ERRORS)
.request(upload_wire::COMMIT_REQUEST)
.response(upload_wire::RECEIVED);

const COMMIT_BATCH: RouteSpec = route(
    HttpMethod::Post,
    BATCH,
    "LinkUploads::commit_batch",
    BodyClass::Batch,
)
.summary("Finish staged files in one idempotent batch; the answer says only which were received")
.params(BATCH_PARAMS)
.errors(BATCH_ERRORS)
.request(upload_wire::BATCH_REQUEST)
.response(upload_wire::BATCH_RESULT);

async fn start(
    State(services): State<Services>,
    Extension(writes): Extension<Arc<WriteCap>>,
    visitor: Visitor,
    body: Body,
) -> Answer {
    let (scope, _slot) = visitor.upload_slot(&services, &writes).await?;
    let body = json_body::read(body, BODY_LIMIT, visitor.request_id).await?;
    let request = upload_wire::start(&body).ok_or_else(|| malformed(visitor.request_id))?;
    let outcome = services
        .link_uploads
        .start_upload(&scope, request)
        .await
        .map_err(refused(visitor.request_id))?;
    Ok(Json(upload_wire::outcome(outcome)).into_response())
}

async fn state(
    State(services): State<Services>,
    visitor: Visitor,
    params: RawPathParams,
) -> Answer {
    let upload = uuid_param(&params, UPLOAD_PARAM, visitor.request_id)?;
    let scope = visitor.upload_scope(&services).await?;
    let state = services
        .link_uploads
        .get_upload(&scope, upload)
        .await
        .map_err(refused(visitor.request_id))?;
    Ok(Json(wire::upload_state(upload, &state)).into_response())
}

async fn abort(
    State(services): State<Services>,
    Extension(writes): Extension<Arc<WriteCap>>,
    visitor: Visitor,
    params: RawPathParams,
) -> Answer {
    let upload = uuid_param(&params, UPLOAD_PARAM, visitor.request_id)?;
    let (scope, _slot) = visitor.upload_slot(&services, &writes).await?;
    services
        .link_uploads
        .abort_upload(&scope, upload)
        .await
        .map_err(refused(visitor.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn put_block(
    State(services): State<Services>,
    visitor: Visitor,
    params: RawPathParams,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let block = BlockRequest::read(&params, &headers, &body, visitor.request_id)?;
    let scope = visitor.upload_scope(&services).await?;
    services
        .link_uploads
        .put_block(
            &scope,
            block.upload,
            block.index,
            block.hash,
            byte_stream(body),
            block.length,
        )
        .await
        .map_err(refused(visitor.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn stage_small(
    State(services): State<Services>,
    Extension(writes): Extension<Arc<WriteCap>>,
    visitor: Visitor,
    params: RawPathParams,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let file = StagedRequest::read(&params, &headers, &body, visitor.request_id)?;
    let (scope, _slot) = visitor.upload_slot(&services, &writes).await?;
    let staged = services
        .link_uploads
        .stage_small(&scope, file.key, file.hash, byte_stream(body), file.length)
        .await
        .map_err(refused(visitor.request_id))?;
    Ok(Json(wire::staged(&staged)).into_response())
}

async fn commit(
    State(services): State<Services>,
    Extension(writes): Extension<Arc<WriteCap>>,
    visitor: Visitor,
    body: Body,
) -> Answer {
    let (scope, _slot) = visitor.upload_slot(&services, &writes).await?;
    let body = json_body::read(body, BODY_LIMIT, visitor.request_id).await?;
    let request = upload_wire::commit(&body).ok_or_else(|| malformed(visitor.request_id))?;
    services
        .link_uploads
        .commit_upload(&scope, request)
        .await
        .map_err(refused(visitor.request_id))?;
    Ok(Json(upload_wire::received()).into_response())
}

async fn commit_batch(
    State(services): State<Services>,
    Extension(writes): Extension<Arc<WriteCap>>,
    visitor: Visitor,
    body: Body,
) -> Answer {
    let (scope, _slot) = visitor.upload_slot(&services, &writes).await?;
    let body = json_body::read(body, BODY_LIMIT, visitor.request_id).await?;
    let request = upload_wire::batch(&body).ok_or_else(|| malformed(visitor.request_id))?;
    let entries = services
        .link_uploads
        .commit_batch(&scope, request)
        .await
        .map_err(refused(visitor.request_id))?;
    Ok(Json(upload_wire::batch_result(&entries)).into_response())
}

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(START, |context, filter| {
            on(filter, start)
                .route_layer(Extension(Arc::clone(&context.write_cap)))
                .with_state(services(context))
        }),
        RouteDef::new(GET_UPLOAD, |context, filter| {
            on(filter, state).with_state(services(context))
        }),
        RouteDef::new(ABORT_UPLOAD, |context, filter| {
            on(filter, abort)
                .route_layer(Extension(Arc::clone(&context.write_cap)))
                .with_state(services(context))
        }),
        RouteDef::new(PUT_BLOCK, |context, filter| {
            on(filter, put_block).with_state(services(context))
        }),
        RouteDef::new(STAGE_SMALL, |context, filter| {
            on(filter, stage_small)
                .route_layer(Extension(Arc::clone(&context.write_cap)))
                .with_state(services(context))
        }),
        RouteDef::new(COMMIT, |context, filter| {
            on(filter, commit)
                .route_layer(Extension(Arc::clone(&context.write_cap)))
                .with_state(services(context))
        }),
        RouteDef::new(COMMIT_BATCH, |context, filter| {
            on(filter, commit_batch)
                .route_layer(Extension(Arc::clone(&context.write_cap)))
                .with_state(services(context))
        }),
    ]
}
