//! Version history (ADR-026): the versions of a file that are still kept, their content, and the restore of one. The
//! same three operations for the owner's file and for a file shared with the caller, who then needs the editor role.

mod handlers;
mod wire;

use axum::routing::on;
use sc_error::ErrorCode;

use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::request::services;
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};

const VERSIONS: &str = "/api/v1/nodes/{node_id}/versions";
const CONTENT: &str = "/api/v1/nodes/{node_id}/versions/{revision_id}/content";
const RESTORATIONS: &str = "/api/v1/nodes/{node_id}/versions/{revision_id}/restorations";
const SHARED_VERSIONS: &str = "/api/v1/received-shares/{share_id}/nodes/{node_id}/versions";
const SHARED_CONTENT: &str =
    "/api/v1/received-shares/{share_id}/nodes/{node_id}/versions/{revision_id}/content";
const SHARED_RESTORATIONS: &str =
    "/api/v1/received-shares/{share_id}/nodes/{node_id}/versions/{revision_id}/restorations";

const SHARE: Param = Param::id(ParamLocation::Path, "share_id", ParamType::Uuid);
const NODE: Param = Param::id(ParamLocation::Path, "node_id", ParamType::Uuid);
const REVISION: Param = Param::id(ParamLocation::Path, "revision_id", ParamType::Uuid);
const AFTER: Param = Param::query("after", ParamType::String);
const LIMIT: Param = Param::query("limit", ParamType::Integer);
const LIST_PARAMS: &[Param] = &[NODE, AFTER, LIMIT];
const ONE_PARAMS: &[Param] = &[NODE, REVISION];
const SHARED_LIST_PARAMS: &[Param] = &[SHARE, NODE, AFTER, LIMIT];
const SHARED_ONE_PARAMS: &[Param] = &[SHARE, NODE, REVISION];

const LIST_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::InvalidCursor,
];
const SHARED_LIST_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::Forbidden,
    ErrorCode::InvalidCursor,
];
const CONTENT_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::RangeNotSatisfiable,
    ErrorCode::ContentUnavailable,
];
const SHARED_CONTENT_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::Forbidden,
    ErrorCode::RangeNotSatisfiable,
    ErrorCode::ContentUnavailable,
];
const RESTORE_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::FileInUse,
    ErrorCode::QuotaExceeded,
];
const SHARED_RESTORE_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::Forbidden,
    ErrorCode::FileInUse,
    ErrorCode::QuotaExceeded,
];

const LIST: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    VERSIONS,
    "FileVersions::list_versions",
    AuthClass::Session,
    BodyClass::None,
)
.summary("The current version of a file and the earlier ones still kept, newest first")
.params(LIST_PARAMS)
.errors(LIST_ERRORS)
.response(wire::VERSION_PAGE);

const LIST_SHARED: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    SHARED_VERSIONS,
    "FileVersions::list_versions",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("The versions of a shared file; 403 for a person who may only view it")
.params(SHARED_LIST_PARAMS)
.errors(SHARED_LIST_ERRORS)
.response(wire::VERSION_PAGE);

const RESTORE: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    RESTORATIONS,
    "FileVersions::restore_version",
    AuthClass::Session,
    BodyClass::Small,
)
.summary("Make an earlier version the current one; the replaced content joins the history; 409 while the file is open for editing; any body is ignored")
.params(ONE_PARAMS)
.errors(RESTORE_ERRORS)
.success(204);

const RESTORE_SHARED: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    SHARED_RESTORATIONS,
    "FileVersions::restore_version",
    AuthClass::SessionOnly,
    BodyClass::Small,
)
.summary("Restore a version of a shared file; 403 for a person who may only view it; any body is ignored")
.params(SHARED_ONE_PARAMS)
.errors(SHARED_RESTORE_ERRORS)
.success(204);

const fn content(method: HttpMethod) -> RouteSpec {
    RouteSpec::new(
        method,
        CONTENT,
        "FileVersions::get_version",
        AuthClass::Session,
        BodyClass::None,
    )
    .summary("The bytes of one version of a file; Range allowed")
    .params(ONE_PARAMS)
    .errors(CONTENT_ERRORS)
    .download()
}

const fn shared_content(method: HttpMethod) -> RouteSpec {
    RouteSpec::new(
        method,
        SHARED_CONTENT,
        "FileVersions::get_version",
        AuthClass::SessionOnly,
        BodyClass::None,
    )
    .summary("The bytes of one version of a shared file; 403 for a person who may only view it")
    .params(SHARED_ONE_PARAMS)
    .errors(SHARED_CONTENT_ERRORS)
    .download()
}

pub(super) fn routes() -> Vec<RouteDef> {
    let mut routes = Vec::new();
    for spec in [LIST, LIST_SHARED] {
        routes.push(RouteDef::new(spec, |context, filter| {
            on(filter, handlers::list).with_state(services(context))
        }));
    }
    for method in [HttpMethod::Get, HttpMethod::Head] {
        for spec in [content(method), shared_content(method)] {
            routes.push(RouteDef::new(spec, |context, filter| {
                on(filter, handlers::content).with_state(services(context))
            }));
        }
    }
    for spec in [RESTORE, RESTORE_SHARED] {
        routes.push(RouteDef::new(spec, |context, filter| {
            let rooms = context.live_edit.clone();
            let restore = move |services, user, params| {
                handlers::restore(services, rooms.clone(), user, params)
            };
            on(filter, restore).with_state(services(context))
        }));
    }
    routes
}
