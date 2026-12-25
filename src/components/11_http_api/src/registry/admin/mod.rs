//! The Admin operations of `api_v1_surface.md` (07 section 4 and 01 section 3): users, quotas, health and
//! invites, all for a signed-in admin. A foreign or unknown target is the port's `NotFound`, the last admin its
//! `LastAdmin` (409).

mod activity;
mod invites;
mod teams;
mod users;
mod wire;

use axum::Extension;
use axum::routing::on;
use sc_error::ErrorCode;

use super::account::DELETION;
use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::request::services;
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};

const USERS: &str = "/api/v1/admin/users";
const USER: &str = "/api/v1/admin/users/{id}";
const USER_QUOTA: &str = "/api/v1/admin/users/{id}/quota";
const SPACE_LIMITS: &str = "/api/v1/admin/space-limits";
const SPACE_LIMIT: &str = "/api/v1/admin/space-limits/{server}";
const HEALTH: &str = "/api/v1/admin/health";
const INVITES: &str = "/api/v1/admin/invites";
const INVITE: &str = "/api/v1/admin/invites/{id}";

const ID: &[Param] = &[Param::id(ParamLocation::Path, "id", ParamType::Uuid)];
/// `main` or a data server's id.
const SERVER: &[Param] = &[Param::id(ParamLocation::Path, "server", ParamType::String)];
const LIST_PARAMS: &[Param] = &[
    Param::query("offset", ParamType::Integer),
    Param::query("limit", ParamType::Integer),
];

const LIST_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest];
const UPDATE_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::LastAdmin,
    ErrorCode::NotFound,
];
const QUOTA_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::NotFound];
const REVOKE_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest];

const LIST_USERS: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    USERS,
    "AdminService::list_users",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("The accounts of the installation with their role, state and usage")
.params(LIST_PARAMS)
.errors(LIST_ERRORS)
.response(wire::USER_LIST);

const UPDATE_USER: RouteSpec = RouteSpec::new(
    HttpMethod::Patch,
    USER,
    "AdminService::update_user",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Change an account's role or state; the last admin cannot be demoted or disabled")
.params(ID)
.errors(UPDATE_ERRORS)
.request(wire::UPDATE_REQUEST)
.success(204);

const DELETE_USER: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    USER,
    "AccountDeletionService::request_as_admin",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Delete somebody else's account with its files; the last admin cannot be deleted, and one's own account goes through DELETE /accounts/me")
.params(ID)
.errors(UPDATE_ERRORS)
.response(DELETION)
.success(202);

const SET_QUOTA: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    USER_QUOTA,
    "AdminService::set_quota",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Set an account's storage limit in bytes, or restore the installation default with null")
.params(ID)
.errors(QUOTA_ERRORS)
.request(wire::QUOTA_REQUEST)
.success(204);

const LIST_SPACE_LIMITS: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    SPACE_LIMITS,
    "AdminService::space_limits",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("The servers that have a space limit; one not listed has only its disk")
.response(wire::SPACE_LIMIT_LIST);

const SET_SPACE_LIMIT: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    SPACE_LIMIT,
    "AdminService::set_space_limit",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Set the most the files of a server may take together in bytes (`main` or a data server's id), or remove the limit with null")
.params(SERVER)
.errors(QUOTA_ERRORS)
.request(wire::SPACE_LIMIT_REQUEST)
.success(204);

const HEALTH_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    HEALTH,
    "AdminService::health",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("The health items of the installation's components")
.response(wire::HEALTH);

const CREATE_INVITE: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    INVITES,
    "InviteService::create_invite",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Create a member invite; the token is in this answer only")
.errors(LIST_ERRORS)
.request(wire::INVITE_REQUEST)
.response(wire::CREATED_INVITE);

const LIST_INVITES: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    INVITES,
    "InviteService::list",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("The invites, without tokens")
.response(wire::INVITE_LIST);

const REVOKE_INVITE: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    INVITE,
    "InviteService::revoke",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Revoke an invite")
.params(ID)
.errors(REVOKE_ERRORS)
.success(204);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(LIST_USERS, |context, filter| {
            on(filter, users::list).with_state(services(context))
        }),
        RouteDef::new(UPDATE_USER, |context, filter| {
            on(filter, users::update).with_state(services(context))
        }),
        RouteDef::new(DELETE_USER, |context, filter| {
            on(filter, users::delete).with_state(services(context))
        }),
        RouteDef::new(SET_QUOTA, |context, filter| {
            on(filter, users::set_quota).with_state(services(context))
        }),
        RouteDef::new(LIST_SPACE_LIMITS, |context, filter| {
            on(filter, users::space_limits).with_state(services(context))
        }),
        RouteDef::new(SET_SPACE_LIMIT, |context, filter| {
            on(filter, users::set_space_limit).with_state(services(context))
        }),
        RouteDef::new(HEALTH_SPEC, |context, filter| {
            on(filter, users::health).with_state(services(context))
        }),
        RouteDef::new(CREATE_INVITE, |context, filter| {
            on(filter, invites::create)
                .layer(Extension(invites::InvitePage::new(&context.public_url)))
                .with_state(services(context))
        }),
        RouteDef::new(LIST_INVITES, |context, filter| {
            on(filter, invites::list).with_state(services(context))
        }),
        RouteDef::new(REVOKE_INVITE, |context, filter| {
            on(filter, invites::revoke).with_state(services(context))
        }),
    ]
    .into_iter()
    .chain(teams::routes())
    .chain(activity::routes())
    .collect()
}
