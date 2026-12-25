//! An item another user shares with the caller (`user_shares.md`, ADR-020): its nodes, their children, the current
//! revisions, the content, the thumbnails and the folder changes, in the shapes of the personal routes. Session
//! only: a device token never reaches another account's files.

mod handlers;

pub(super) use handlers::open;

use axum::routing::on;
use sc_error::ErrorCode;

use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::request::services;
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};
use super::tree::wire;

const NODES: &str = "/api/v1/received-shares/{share_id}/nodes";
const NODE: &str = "/api/v1/received-shares/{share_id}/nodes/{id}";
const CHILDREN: &str = "/api/v1/received-shares/{share_id}/nodes/{id}/children";
const REVISION: &str = "/api/v1/received-shares/{share_id}/revisions/{id}";
const NODE_CONTENT: &str = "/api/v1/received-shares/{share_id}/nodes/{node_id}/content";
const REVISION_CONTENT: &str = "/api/v1/received-shares/{share_id}/revisions/{revision_id}/content";
const THUMBNAIL: &str = "/api/v1/received-shares/{share_id}/nodes/{node_id}/thumbnail";
const TRANSCODE: &str = "/api/v1/received-shares/{share_id}/nodes/{node_id}/transcode";

const SHARE: Param = Param::id(ParamLocation::Path, "share_id", ParamType::Uuid);
const ID: Param = Param::id(ParamLocation::Path, "id", ParamType::Uuid);
const NODE_ID: Param = Param::id(ParamLocation::Path, "node_id", ParamType::Uuid);
const BY_ID: &[Param] = &[SHARE, ID];
const PARENT: Param = Param::id(ParamLocation::Body, "parent_id", ParamType::Uuid);
const CREATE_PARAMS: &[Param] = &[SHARE, PARENT];
const UPDATE_PARAMS: &[Param] = &[SHARE, ID, PARENT];
const DELETE_PARAMS: &[Param] = &[
    SHARE,
    ID,
    Param::id(ParamLocation::Query, "base_revision", ParamType::Uuid),
];
const CHILDREN_PARAMS: &[Param] = &[
    SHARE,
    ID,
    Param::query("after", ParamType::String),
    Param::query("limit", ParamType::Integer),
    Param::query("kind", ParamType::String),
];
const FILE_PARAMS: &[Param] = &[SHARE, NODE_ID];
const REVISION_PARAMS: &[Param] = &[
    SHARE,
    Param::id(ParamLocation::Path, "revision_id", ParamType::Uuid),
];
const THUMBNAIL_PARAMS: &[Param] = &[SHARE, NODE_ID, Param::query("size", ParamType::String)];

const NOT_FOUND: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::NotFound];
const CHILDREN_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::NotAFolder,
    ErrorCode::InvalidCursor,
];
const CREATE_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidName,
    ErrorCode::NameConflict,
    ErrorCode::NotFound,
    ErrorCode::NotAFolder,
];
const UPDATE_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidName,
    ErrorCode::NameConflict,
    ErrorCode::Cycle,
    ErrorCode::VaultBoundary,
    ErrorCode::NotAFolder,
    ErrorCode::NotFound,
];
const DELETE_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::EditedSince,
    ErrorCode::VaultBoundary,
    ErrorCode::NotFound,
];
const CONTENT_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::RangeNotSatisfiable,
    ErrorCode::ContentUnavailable,
];
const DERIVED_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::ThumbnailNotReady,
    ErrorCode::ThumbnailUnavailable,
    ErrorCode::RangeNotSatisfiable,
    ErrorCode::ContentUnavailable,
];

/// The owner is the port method that decides whether the share reaches the item.
const fn read(method: HttpMethod, path: &'static str, owner: &'static str) -> RouteSpec {
    RouteSpec::new(method, path, owner, AuthClass::SessionOnly, BodyClass::None)
}

const GET_NODE: RouteSpec = read(HttpMethod::Get, NODE, "SharedTree::get_node")
    .summary(
        "A node of a shared item with its current revision; the shared item itself has no parent",
    )
    .params(BY_ID)
    .errors(NOT_FOUND)
    .response(wire::NODE_VIEW);

const CREATE_FOLDER: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    NODES,
    "SharedTree::create_folder",
    AuthClass::SessionOnly,
    BodyClass::Small,
)
.summary("Create a folder in a shared folder; 403 for a share that only lets view")
.params(CREATE_PARAMS)
.errors(CREATE_ERRORS)
.request(wire::CREATE_FOLDER_REQUEST)
.response(wire::NODE_VIEW)
.success(201);

const UPDATE_NODE: RouteSpec = RouteSpec::new(
    HttpMethod::Patch,
    NODE,
    "SharedTree::update_node",
    AuthClass::SessionOnly,
    BodyClass::Small,
)
.summary("Rename or move what lies below the shared item, within it; 403 for the item itself")
.params(UPDATE_PARAMS)
.errors(UPDATE_ERRORS)
.request(wire::UPDATE_NODE_REQUEST)
.response(wire::NODE_VIEW);

const DELETE_NODE: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    NODE,
    "SharedTree::delete_node",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("Delete what lies below the shared item; 403 for the item itself")
.params(DELETE_PARAMS)
.errors(DELETE_ERRORS)
.success(204);

const LIST_CHILDREN: RouteSpec = read(HttpMethod::Get, CHILDREN, "SharedTree::list_children")
    .summary("The live children of a shared folder by name key, vaults left out; `kind=folder` for the folders alone")
    .params(CHILDREN_PARAMS)
    .errors(CHILDREN_ERRORS)
    .response(wire::NODE_LISTING);

const GET_REVISION: RouteSpec = read(HttpMethod::Get, REVISION, "SharedTree::get_revision")
    .summary("The current revision of a shared file with its blocklist; an older one is 404")
    .params(BY_ID)
    .errors(NOT_FOUND)
    .response(wire::REVISION_VIEW);

const fn node_content(method: HttpMethod) -> RouteSpec {
    read(method, NODE_CONTENT, "SharedTree::resolve_live_file")
        .summary("The bytes of a shared file's current revision; Range allowed")
        .params(FILE_PARAMS)
        .errors(CONTENT_ERRORS)
        .download()
}

const fn revision_content(method: HttpMethod) -> RouteSpec {
    read(method, REVISION_CONTENT, "SharedTree::get_revision")
        .summary("The bytes of a shared file's current revision by its id; an older one is 404")
        .params(REVISION_PARAMS)
        .errors(CONTENT_ERRORS)
        .download()
}

const fn thumbnail(method: HttpMethod) -> RouteSpec {
    read(method, THUMBNAIL, "SharedTree::resolve_live_file")
        .summary("A shared file's WebP thumbnail (`size` small or preview)")
        .params(THUMBNAIL_PARAMS)
        .errors(DERIVED_ERRORS)
        .download()
}

const fn transcode(method: HttpMethod) -> RouteSpec {
    read(method, TRANSCODE, "SharedTree::resolve_live_file")
        .summary("A shared file's MP4 transcode; Range allowed")
        .params(FILE_PARAMS)
        .errors(DERIVED_ERRORS)
        .download()
}

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(GET_NODE, |context, filter| {
            on(filter, handlers::get_node).with_state(services(context))
        }),
        RouteDef::new(CREATE_FOLDER, |context, filter| {
            on(filter, handlers::create_folder).with_state(services(context))
        }),
        RouteDef::new(UPDATE_NODE, |context, filter| {
            on(filter, handlers::update_node).with_state(services(context))
        }),
        RouteDef::new(DELETE_NODE, |context, filter| {
            on(filter, handlers::delete_node).with_state(services(context))
        }),
        RouteDef::new(LIST_CHILDREN, |context, filter| {
            on(filter, handlers::list_children).with_state(services(context))
        }),
        RouteDef::new(GET_REVISION, |context, filter| {
            on(filter, handlers::get_revision).with_state(services(context))
        }),
        RouteDef::new(node_content(HttpMethod::Get), |context, filter| {
            on(filter, handlers::node_content).with_state(services(context))
        }),
        RouteDef::new(node_content(HttpMethod::Head), |context, filter| {
            on(filter, handlers::node_content).with_state(services(context))
        }),
        RouteDef::new(revision_content(HttpMethod::Get), |context, filter| {
            on(filter, handlers::revision_content).with_state(services(context))
        }),
        RouteDef::new(revision_content(HttpMethod::Head), |context, filter| {
            on(filter, handlers::revision_content).with_state(services(context))
        }),
        RouteDef::new(thumbnail(HttpMethod::Get), |context, filter| {
            on(filter, handlers::thumbnail).with_state(services(context))
        }),
        RouteDef::new(thumbnail(HttpMethod::Head), |context, filter| {
            on(filter, handlers::thumbnail).with_state(services(context))
        }),
        RouteDef::new(transcode(HttpMethod::Get), |context, filter| {
            on(filter, handlers::transcode).with_state(services(context))
        }),
        RouteDef::new(transcode(HttpMethod::Head), |context, filter| {
            on(filter, handlers::transcode).with_state(services(context))
        }),
    ]
}
