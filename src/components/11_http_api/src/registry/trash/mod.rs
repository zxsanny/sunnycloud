//! The user trash (ADR-008, AZ-4698): what the caller deleted within the retention, newest first, and the restore of
//! one item with everything deleted with it.

mod handlers;
mod wire;

use axum::routing::on;
use sc_error::ErrorCode;

use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::request::services;
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};

const TRASH_ITEMS: &str = "/api/v1/trash-items";
const RESTORATIONS: &str = "/api/v1/trash-items/{id}/restorations";

const LIST_PARAMS: &[Param] = &[
    Param::query("after", ParamType::String),
    Param::query("limit", ParamType::Integer),
];
const RESTORE_PARAMS: &[Param] = &[Param::id(ParamLocation::Path, "id", ParamType::Uuid)];

const LIST_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::InvalidCursor];
const RESTORE_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::QuotaExceeded,
];

const LIST: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    TRASH_ITEMS,
    "TreeTrash::list_trash",
    AuthClass::Session,
    BodyClass::None,
)
.summary("What the caller deleted and can still restore, newest first; a folder's contents come back with it")
.params(LIST_PARAMS)
.errors(LIST_ERRORS)
.response(wire::TRASH_PAGE);

const RESTORE_ITEM: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    RESTORATIONS,
    "TreeTrash::restore_from_trash",
    AuthClass::Session,
    BodyClass::Small,
)
.summary("Restore a trash item and everything deleted with it, in its folder or in the root folder `Restored`; any body is ignored")
.params(RESTORE_PARAMS)
.errors(RESTORE_ERRORS)
.response(wire::RESTORED);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(LIST, |context, filter| {
            on(filter, handlers::list).with_state(services(context))
        }),
        RouteDef::new(RESTORE_ITEM, |context, filter| {
            on(filter, handlers::restore).with_state(services(context))
        }),
    ]
}
