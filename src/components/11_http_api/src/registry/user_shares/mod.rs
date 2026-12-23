//! Sharing with users (`user_shares.md`, ADR-020): finding a person, the people with access to an item, and the
//! items shared with the caller. Session only: a device token never manages shares.

mod handlers;
pub(crate) mod wire;

use axum::routing::on;
use sc_error::ErrorCode;

use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::request::services;
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};

const PEOPLE: &str = "/api/v1/people";
const MEMBERS: &str = "/api/v1/nodes/{id}/members";
const MEMBER: &str = "/api/v1/nodes/{id}/members/{member_id}";
const RECEIVED: &str = "/api/v1/received-shares";
const RECEIVED_ONE: &str = "/api/v1/received-shares/{share_id}";

const NODE_ID: Param = Param::id(ParamLocation::Path, "id", ParamType::Uuid);
const PEOPLE_PARAMS: &[Param] = &[Param::query("name", ParamType::String)];
const MEMBERS_PARAMS: &[Param] = &[NODE_ID];
const MEMBER_PARAMS: &[Param] = &[
    NODE_ID,
    Param::id(ParamLocation::Path, "member_id", ParamType::Uuid),
];
const SHARE_PARAMS: &[Param] = &[Param::id(ParamLocation::Path, "share_id", ParamType::Uuid)];

const BAD_REQUEST: &[ErrorCode] = &[ErrorCode::InvalidRequest];
const GRANT_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::NotFound,
    ErrorCode::TargetNotShareable,
];

const FIND: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    PEOPLE,
    "PeopleDirectory::find",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("Up to 20 other users whose name contains `name`; ids and names only")
.params(PEOPLE_PARAMS)
.errors(BAD_REQUEST)
.response(wire::PERSON_LIST);

const LIST: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    MEMBERS,
    "UserShareService::list",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("The people the caller shares an item with; empty for an item that is not the caller's")
.params(MEMBERS_PARAMS)
.errors(BAD_REQUEST)
.response(wire::MEMBER_LIST);

const GRANT: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    MEMBER,
    "UserShareService::grant",
    AuthClass::SessionOnly,
    BodyClass::Small,
)
.summary("Share an item with a user, or change what that user may do")
.params(MEMBER_PARAMS)
.errors(GRANT_ERRORS)
.request(wire::GRANT_REQUEST)
.response(wire::GRANTED);

const END: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    MEMBER,
    "UserShareService::end",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("Stop sharing an item with a user; 204 also when it was not shared")
.params(MEMBER_PARAMS)
.errors(BAD_REQUEST)
.success(204);

const RECEIVED_LIST: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    RECEIVED,
    "UserShareService::received",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("The items other users share with the caller, newest first")
.response(wire::RECEIVED_LIST);

const LEAVE: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    RECEIVED_ONE,
    "UserShareService::leave",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("Give up an item shared with the caller; 204 also when there is no such share")
.params(SHARE_PARAMS)
.errors(BAD_REQUEST)
.success(204);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(FIND, |context, filter| {
            on(filter, handlers::find).with_state(services(context))
        }),
        RouteDef::new(LIST, |context, filter| {
            on(filter, handlers::list).with_state(services(context))
        }),
        RouteDef::new(GRANT, |context, filter| {
            on(filter, handlers::grant).with_state(services(context))
        }),
        RouteDef::new(END, |context, filter| {
            on(filter, handlers::end).with_state(services(context))
        }),
        RouteDef::new(RECEIVED_LIST, |context, filter| {
            on(filter, handlers::received).with_state(services(context))
        }),
        RouteDef::new(LEAVE, |context, filter| {
            on(filter, handlers::leave).with_state(services(context))
        }),
    ]
}
