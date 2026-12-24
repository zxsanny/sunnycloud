//! Uploads and commits into an item another user shares with the caller (`user_shares.md`, ADR-020), in the shapes of
//! the personal routes. Session only: a device token never reaches another account's files.

mod handlers;

use axum::routing::on;
use sc_error::ErrorCode;

use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::request::services;
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};
use super::transfer::{HASH_HEADER, UPLOAD_ID, wire};

const UPLOADS: &str = "/api/v1/received-shares/{share_id}/uploads";
const UPLOAD: &str = "/api/v1/received-shares/{share_id}/uploads/{upload_id}";
const BLOCK: &str = "/api/v1/received-shares/{share_id}/uploads/{upload_id}/blocks/{index}";
const STAGED: &str = "/api/v1/received-shares/{share_id}/staged-uploads/{staged_key}";
const COMMITS: &str = "/api/v1/received-shares/{share_id}/commits";
const BATCH: &str = "/api/v1/received-shares/{share_id}/commits:batch";

const SHARE: Param = Param::id(ParamLocation::Path, "share_id", ParamType::Uuid);
const PARENT: Param = Param::id(ParamLocation::Body, "parent_id", ParamType::Uuid);
const BASE: Param = Param::id(ParamLocation::Body, "base_revision", ParamType::Uuid);

const START_PARAMS: &[Param] = &[SHARE, PARENT, BASE];
const UPLOAD_PARAMS: &[Param] = &[SHARE, UPLOAD_ID];
const BLOCK_PARAMS: &[Param] = &[
    SHARE,
    UPLOAD_ID,
    Param::path("index", ParamType::Integer),
    HASH_HEADER.required(),
];
const STAGED_PARAMS: &[Param] = &[
    SHARE,
    Param::id(ParamLocation::Path, "staged_key", ParamType::Uuid),
    HASH_HEADER,
];
const COMMIT_PARAMS: &[Param] = &[
    SHARE,
    Param::id(ParamLocation::Body, "upload_id", ParamType::Uuid),
    PARENT,
    BASE,
];
const BATCH_PARAMS: &[Param] = &[
    SHARE,
    Param::id(ParamLocation::Body, "staged_key", ParamType::Uuid),
    PARENT,
    BASE,
];

const START_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::InvalidName,
    ErrorCode::ParentNotFound,
    ErrorCode::NotAFolder,
    ErrorCode::SizeTooLarge,
    ErrorCode::QuotaExceeded,
    ErrorCode::SessionCapExceeded,
    ErrorCode::FreeSpaceFloor,
];
const UPLOAD_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::UploadSessionGone,
];
const BLOCK_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::UploadSessionGone,
    ErrorCode::LengthRequired,
    ErrorCode::BlockLengthMismatch,
    ErrorCode::BlockHashMismatch,
    ErrorCode::BlockConflict,
    ErrorCode::Overloaded,
    ErrorCode::FreeSpaceFloor,
];
const STAGED_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::QuotaExceeded,
    ErrorCode::StagedCapReached,
    ErrorCode::BlockHashMismatch,
    ErrorCode::BlockLengthMismatch,
    ErrorCode::LengthRequired,
    ErrorCode::FreeSpaceFloor,
    ErrorCode::Overloaded,
];
const COMMIT_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::NeedBlocks,
    ErrorCode::BlocklistMismatch,
    ErrorCode::UploadSessionGone,
    ErrorCode::InvalidName,
    ErrorCode::ParentDeleted,
    ErrorCode::ParentNotFound,
    ErrorCode::NotAFolder,
];
const BATCH_ERRORS: &[ErrorCode] = &[
    ErrorCode::NotFound,
    ErrorCode::BatchTooLarge,
    ErrorCode::CommitIdReused,
];

const fn route(
    method: HttpMethod,
    path: &'static str,
    owner: &'static str,
    body: BodyClass,
) -> RouteSpec {
    RouteSpec::new(method, path, owner, AuthClass::SessionOnly, body)
}

const START: RouteSpec = route(
    HttpMethod::Post,
    UPLOADS,
    "SharedUploads::start_upload",
    BodyClass::Small,
)
.summary("Start or resume a large upload into a shared item; 403 for a share that only lets view")
.params(START_PARAMS)
.errors(START_ERRORS)
.request(wire::START_REQUEST)
.response(wire::START_RESPONSE);

const GET_UPLOAD: RouteSpec = route(
    HttpMethod::Get,
    UPLOAD,
    "SharedUploads::get_upload",
    BodyClass::None,
)
.summary("The blocks an upload of the caller into a shared item still needs")
.params(UPLOAD_PARAMS)
.errors(UPLOAD_ERRORS)
.response(wire::UPLOAD_STATE);

const ABORT_UPLOAD: RouteSpec = route(
    HttpMethod::Delete,
    UPLOAD,
    "SharedUploads::abort_upload",
    BodyClass::None,
)
.summary("Abort an upload of the caller into a shared item and release its reservation")
.params(UPLOAD_PARAMS)
.errors(UPLOAD_ERRORS)
.success(204);

const PUT_BLOCK: RouteSpec = route(
    HttpMethod::Put,
    BLOCK,
    "SharedUploads::put_block",
    BodyClass::Block,
)
.summary("One block of an upload into a shared item, as on the personal route")
.params(BLOCK_PARAMS)
.errors(BLOCK_ERRORS)
.success(204);

const STAGE_SMALL: RouteSpec = route(
    HttpMethod::Put,
    STAGED,
    "SharedUploads::stage_small",
    BodyClass::Staged,
)
.summary("A whole small file for a shared item in one request; idempotent by its key")
.params(STAGED_PARAMS)
.errors(STAGED_ERRORS)
.response(wire::STAGED);

const COMMIT: RouteSpec = route(
    HttpMethod::Post,
    COMMITS,
    "SharedUploads::commit_upload",
    BodyClass::Finish,
)
.summary("Publish one finished upload in the shared item, in the caller's name")
.params(COMMIT_PARAMS)
.errors(COMMIT_ERRORS)
.request(wire::COMMIT_REQUEST)
.response(wire::COMMITTED);

const COMMIT_BATCH: RouteSpec = route(
    HttpMethod::Post,
    BATCH,
    "SharedUploads::commit_batch",
    BodyClass::Batch,
)
.summary("Publish staged files in the shared item in one idempotent batch, in the caller's name")
.params(BATCH_PARAMS)
.errors(BATCH_ERRORS)
.request(wire::BATCH_REQUEST)
.response(wire::BATCH_RESULT);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(START, |context, filter| {
            on(filter, handlers::start).with_state(services(context))
        }),
        RouteDef::new(GET_UPLOAD, |context, filter| {
            on(filter, handlers::state).with_state(services(context))
        }),
        RouteDef::new(ABORT_UPLOAD, |context, filter| {
            on(filter, handlers::abort).with_state(services(context))
        }),
        RouteDef::new(PUT_BLOCK, |context, filter| {
            on(filter, handlers::put_block).with_state(services(context))
        }),
        RouteDef::new(STAGE_SMALL, |context, filter| {
            on(filter, handlers::stage_small).with_state(services(context))
        }),
        RouteDef::new(COMMIT, |context, filter| {
            on(filter, handlers::commit).with_state(services(context))
        }),
        RouteDef::new(COMMIT_BATCH, |context, filter| {
            on(filter, handlers::commit_batch).with_state(services(context))
        }),
    ]
}
