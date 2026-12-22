//! The data server operations of AZ-4516 (`ports.md` 21): the join exchange (public), the routes a data server calls
//! with its own bearer token (`AuthClass::DataServer`), and the admin routes that add, list, rotate and revoke data
//! servers and read or override the key rotation gate (`AuthClass::Admin`).
//!
//! The data server routes never take the data server from the path, query or body: the token check names it. When
//! 12 wired no data server ports, every one of these routes answers the same 403.
//!
//! The replication tunnel (AZ-4518) is a data server route too: `tunnel.rs`. The status report and the admin's
//! whole-site status (AZ-4520): `status.rs`.

mod admin;
mod handlers;
mod hub;
mod join;
pub(super) mod range;
mod status;
mod tunnel;
mod wire;

use std::sync::Arc;

use axum::routing::on;
use sc_error::ErrorCode;

use super::RouteContext;
use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};
use hub::Hub;

pub(super) use handlers::{offered_piece, stored_response};
pub(super) use wire::{NO_MEMBERS, PIECE_ANSWER};

const ENROLMENTS: &str = "/api/v1/data-server-enrolments";
const BUNDLE: &str = "/api/v1/data-server/key-bundles/current";
const CONFIRMATION: &str = "/api/v1/data-server/key-bundles/{version}/confirmation";
const WANTED: &str = "/api/v1/data-server/wanted-blobs";
const STORED: &str = "/api/v1/data-server/stored-blobs/{blob_id}";
const NEEDS: &str = "/api/v1/data-server/repair-needs";
const PIECE: &str = "/api/v1/data-server/repair-offers/{blob_id}/pieces/{offset}";
const TUNNEL: &str = "/api/v1/data-server/replication-tunnel";
const STATUS_REPORT: &str = "/api/v1/data-server/status-report";
const READINESS: &str = "/api/v1/data-server/readiness";
const STATUSES: &str = "/api/v1/admin/data-server-statuses";
const SERVERS: &str = "/api/v1/admin/data-servers";
const SERVER: &str = "/api/v1/admin/data-servers/{id}";
const ROTATIONS: &str = "/api/v1/admin/data-servers/{id}/token-rotations";
const GATE: &str = "/api/v1/admin/master-keys/{key}/data-server-gate";
/// A literal segment: the router takes it before `{key}`, which is a whole number.
const NEWEST_GATE: &str = "/api/v1/admin/master-keys/newest/data-server-gate";
const OVERRIDE: &str = "/api/v1/admin/master-keys/{key}/data-server-gate-override";

const BLOB_ID: Param = Param::id(ParamLocation::Path, "blob_id", ParamType::Uuid);
const RANGE: Param = Param {
    name: "Range",
    location: ParamLocation::Header,
    ty: ParamType::String,
    id: false,
    required: false,
};

const PAGE: &[Param] = &[
    Param::query("after", ParamType::Uuid),
    Param::query("limit", ParamType::Integer),
];
const VERSION: &[Param] = &[Param::path("version", ParamType::Integer)];
const STORED_PARAMS: &[Param] = &[BLOB_ID, RANGE];
pub(in crate::registry) const PIECE_PARAMS: &[Param] = &[
    BLOB_ID,
    Param::path("offset", ParamType::Integer),
    Param::query("stored_len", ParamType::Integer).required(),
];
const SERVER_ID: &[Param] = &[Param::id(ParamLocation::Path, "id", ParamType::Uuid)];
const KEY: &[Param] = &[Param::path("key", ParamType::Integer)];

const REFUSED: &[ErrorCode] = &[ErrorCode::Forbidden];
const BUNDLE_ERRORS: &[ErrorCode] = &[ErrorCode::NotFound];
const CONFIRM_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::NotFound];
const PAGE_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest];
const STORED_ERRORS: &[ErrorCode] = &[
    ErrorCode::ContentUnavailable,
    ErrorCode::InvalidRequest,
    ErrorCode::RangeNotSatisfiable,
];
pub(in crate::registry) const PIECE_ERRORS: &[ErrorCode] =
    &[ErrorCode::InvalidRequest, ErrorCode::PreconditionFailed];
const ADD_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidName, ErrorCode::InvalidRequest];
const REPORT_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest];
const TARGET_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::NotFound];

const ENROL: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    ENROLMENTS,
    "DataServerEnrolment::join",
    AuthClass::Public,
    BodyClass::Auth,
)
.summary("Exchange a one-time join code and the data server's public key for its own token; every refusal is alike")
.errors(REFUSED)
.request(wire::JOIN_REQUEST)
.response(wire::ENROLLED);

const KEY_BUNDLE: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    BUNDLE,
    "KeyDelivery::sealed_bundle",
    AuthClass::DataServer,
    BodyClass::None,
)
.summary("The current key bundle, sealed to the calling data server's public key")
.errors(BUNDLE_ERRORS)
.response(wire::BUNDLE);

const CONFIRM_KEYS: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    CONFIRMATION,
    "KeyDelivery::confirm",
    AuthClass::DataServer,
    BodyClass::Small,
)
.summary("Confirm the key ids the data server now holds for a bundle version; says whether the new replication password is live")
.params(VERSION)
.errors(CONFIRM_ERRORS)
.request(wire::CONFIRM_REQUEST)
.response(wire::CONFIRMED);

const WANTED_BLOBS: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    WANTED,
    "CopySource::wanted",
    AuthClass::DataServer,
    BodyClass::None,
)
.summary("A page of the files the data server must hold, in blob id order")
.params(PAGE)
.errors(PAGE_ERRORS)
.response(wire::WANTED);

const STORED_BLOB: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    STORED,
    "CopySource::open_stored",
    AuthClass::DataServer,
    BodyClass::None,
)
.summary("The stored (encrypted) bytes of one file, whole or one closed byte range (206); another range is 416")
.params(STORED_PARAMS)
.errors(STORED_ERRORS)
.download();

const REPAIR_NEEDS: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    NEEDS,
    "CopySource::needs_repair",
    AuthClass::DataServer,
    BodyClass::None,
)
.summary("A page of the files the main server needs repaired, in blob id order")
.params(PAGE)
.errors(PAGE_ERRORS)
.response(wire::REPAIR_NEEDS);

const REPAIR_PIECE: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    PIECE,
    "RepairIntake::offer_piece",
    AuthClass::DataServer,
    BodyClass::Piece,
)
.summary("One piece of a repair offer starting at `offset`: answers the staged length, or the decision after the last piece; 412 when the file needs no repair")
.params(PIECE_PARAMS)
.errors(PIECE_ERRORS)
.response(wire::PIECE_ANSWER);

const REPLICATION_TUNNEL: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    TUNNEL,
    "ReplicationTunnel::forward",
    AuthClass::DataServer,
    BodyClass::None,
)
.summary("A WebSocket carrying one PostgreSQL replication connection (TLS inside) to the main database and back")
.success(101)
.errors(REFUSED);

const ADD_SERVER: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    SERVERS,
    "DataServerEnrolment::add",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Add a data server waiting for its join; the join code is in this answer only")
.errors(ADD_ERRORS)
.request(wire::ADD_REQUEST)
.response(wire::ADDED);

const LIST_SERVERS: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    SERVERS,
    "DataServerEnrolment::list",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("The data servers, revoked ones included, without tokens or keys")
.response(wire::DATA_SERVER_LIST);

const ROTATE_TOKEN: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    ROTATIONS,
    "DataServerEnrolment::rotate",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Ask for a new token; the data server receives it at its next authenticated request")
.params(SERVER_ID)
.errors(TARGET_ERRORS)
.request(wire::NO_MEMBERS)
.success(204);

const REVOKE_SERVER: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    SERVER,
    "DataServerEnrolment::revoke",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Revoke a data server: its token and replication login stop working")
.params(SERVER_ID)
.errors(TARGET_ERRORS)
.success(204);

const KEY_GATE: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    GATE,
    "KeyDelivery::gate",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Whether a master key may become current, and the data servers that have not confirmed holding it")
.params(KEY)
.errors(TARGET_ERRORS)
.response(wire::KEY_GATE);

const NEWEST_KEY_GATE: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    NEWEST_GATE,
    "KeyDelivery::newest_gate",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("The gate of the newest master key of the main server's ring (the key that becomes current next), with the data servers that have not confirmed holding it")
.response(wire::KEY_GATE);

const REPORT_STATUS: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    STATUS_REPORT,
    "DataServerStatusBoard::report",
    AuthClass::DataServer,
    BodyClass::Small,
)
.summary(
    "Replace the calling data server's last status report: figures and alarms, ids and counts only",
)
.errors(REPORT_ERRORS)
.request(status::REPORT);

const DATA_SERVER_READINESS: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    READINESS,
    "KeyDelivery::newest_gate",
    AuthClass::DataServer,
    BodyClass::None,
)
.summary("For the calling data server's completeness check: the main server's release, and whether it confirmed the newest master key; reads only")
.response(wire::READINESS);

const SITE_STATUS: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    STATUSES,
    "DataServerStatusBoard::site",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Every enrolled data server's status: what it still misses, how far its database copy is behind, its space and the alarms in force")
.response(status::SITE);

const KEY_GATE_OVERRIDE: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    OVERRIDE,
    "KeyDelivery::override_gate",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Let a master key become current although some data servers do not hold it yet")
.params(KEY)
.errors(TARGET_ERRORS)
.request(wire::NO_MEMBERS)
.response(wire::KEY_GATE);

fn hub(context: &RouteContext) -> Arc<Hub> {
    Arc::new(Hub {
        ports: context.data_servers.clone(),
        clock: Arc::clone(&context.services.clock),
    })
}

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(ENROL, |context, filter| {
            on(filter, join::join).with_state(hub(context))
        }),
        RouteDef::new(KEY_BUNDLE, |context, filter| {
            on(filter, handlers::key_bundle).with_state(hub(context))
        }),
        RouteDef::new(CONFIRM_KEYS, |context, filter| {
            on(filter, handlers::confirm_keys).with_state(hub(context))
        }),
        RouteDef::new(WANTED_BLOBS, |context, filter| {
            on(filter, handlers::wanted).with_state(hub(context))
        }),
        RouteDef::new(STORED_BLOB, |context, filter| {
            on(filter, handlers::stored_blob).with_state(hub(context))
        }),
        RouteDef::new(REPAIR_NEEDS, |context, filter| {
            on(filter, handlers::repair_needs).with_state(hub(context))
        }),
        RouteDef::new(REPAIR_PIECE, |context, filter| {
            on(filter, handlers::repair_piece).with_state(hub(context))
        }),
        RouteDef::new(REPLICATION_TUNNEL, |context, filter| {
            on(filter, tunnel::tunnel).with_state(hub(context))
        }),
        RouteDef::new(ADD_SERVER, |context, filter| {
            on(filter, admin::add).with_state(hub(context))
        }),
        RouteDef::new(LIST_SERVERS, |context, filter| {
            on(filter, admin::list).with_state(hub(context))
        }),
        RouteDef::new(ROTATE_TOKEN, |context, filter| {
            on(filter, admin::rotate).with_state(hub(context))
        }),
        RouteDef::new(REVOKE_SERVER, |context, filter| {
            on(filter, admin::revoke).with_state(hub(context))
        }),
        RouteDef::new(KEY_GATE, |context, filter| {
            on(filter, admin::gate).with_state(hub(context))
        }),
        RouteDef::new(NEWEST_KEY_GATE, |context, filter| {
            on(filter, admin::newest_gate).with_state(hub(context))
        }),
        RouteDef::new(KEY_GATE_OVERRIDE, |context, filter| {
            on(filter, admin::override_gate).with_state(hub(context))
        }),
        RouteDef::new(REPORT_STATUS, |context, filter| {
            on(filter, status::report).with_state(hub(context))
        }),
        RouteDef::new(SITE_STATUS, |context, filter| {
            on(filter, status::site).with_state(hub(context))
        }),
        RouteDef::new(DATA_SERVER_READINESS, |context, filter| {
            on(filter, handlers::readiness).with_state(hub(context))
        }),
    ]
}
