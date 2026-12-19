//! The user trash (ADR-008, AZ-4698): what the caller deleted within the retention, newest first, and the restore of
//! one item with everything deleted with it; delete forever of one item or of the whole trash (AZ-4699).

mod handlers;
mod wire;

use axum::routing::on;
use sc_error::ErrorCode;

use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::request::services;
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};

const TRASH_ITEMS: &str = "/api/v1/trash-items";
const TRASH_ITEM: &str = "/api/v1/trash-items/{id}";
const RESTORATIONS: &str = "/api/v1/trash-items/{id}/restorations";

const LIST_PARAMS: &[Param] = &[
    Param::query("after", ParamType::String),
    Param::query("limit", ParamType::Integer),
];
const RESTORE_PARAMS: &[Param] = &[Param::id(ParamLocation::Path, "id", ParamType::Uuid)];

const ERASE_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::NotFound];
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

const ERASE_ITEM: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    TRASH_ITEM,
    "TreeTrash::erase_from_trash",
    AuthClass::Session,
    BodyClass::None,
)
.summary(
    "Delete a trash item and everything deleted with it for good; a vault root frees the vault",
)
.params(RESTORE_PARAMS)
.errors(ERASE_ERRORS)
.success(204);

const EMPTY: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    TRASH_ITEMS,
    "TreeTrash::empty_trash",
    AuthClass::Session,
    BodyClass::None,
)
.summary("Delete every trash item for good")
.response(wire::EMPTIED);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(LIST, |context, filter| {
            on(filter, handlers::list).with_state(services(context))
        }),
        RouteDef::new(RESTORE_ITEM, |context, filter| {
            on(filter, handlers::restore).with_state(services(context))
        }),
        RouteDef::new(ERASE_ITEM, |context, filter| {
            on(filter, handlers::erase).with_state(services(context))
        }),
        RouteDef::new(EMPTY, |context, filter| {
            on(filter, handlers::empty).with_state(services(context))
        }),
    ]
}
