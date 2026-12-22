//! The operations of computers that lend disk space (AZ-4742, ADR-023): the join exchange (public), the routes such a
//! computer calls with its own token (`AuthClass::StorageMachine`), a person's own computers (session) and the
//! administrator's view of all of them.
//!
//! The computer always starts the exchange, and it is named by its token, never by the path, query or body. A removed
//! computer is answered only where it gives back files that exist nowhere else, gets the order to erase everything, and says
//! that it did.

mod channel;
mod machine;
mod people;
mod wire;

use axum::routing::on;
use sc_error::ErrorCode;

use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::data_server::{PIECE_ANSWER, PIECE_ERRORS, PIECE_PARAMS};
use super::request::services;
use super::spec::{Param, ParamLocation, ParamType, RouteDef, RouteSpec};

const JOINS: &str = "/api/v1/storage-machine-joins";
const WORK: &str = "/api/v1/storage-machine/work-orders";
const STORED: &str = "/api/v1/storage-machine/stored-blobs/{blob_id}";
const HELD: &str = "/api/v1/storage-machine/held-copies";
const LOST: &str = "/api/v1/storage-machine/lost-copies";
const ERASED: &str = "/api/v1/storage-machine/erased-copies";
const ANSWERS: &str = "/api/v1/storage-machine/answers";
const PIECE: &str = "/api/v1/storage-machine/repair-offers/{blob_id}/pieces/{offset}";
const READING: &str = "/api/v1/storage-machine/reading-channel";
const FULL_ERASURES: &str = "/api/v1/storage-machine/full-erasures";
const OWN: &str = "/api/v1/storage-machines";
const OWN_ONE: &str = "/api/v1/storage-machines/{id}";
const ALL: &str = "/api/v1/admin/storage-machines";
const ONE: &str = "/api/v1/admin/storage-machines/{id}";
const PERMISSION: &str = "/api/v1/admin/users/{id}/storage-lending";
const RELEASES: &str = "/api/v1/admin/storage-erase-releases";

const STORED_PARAMS: &[Param] = &[
    Param::id(ParamLocation::Path, "blob_id", ParamType::Uuid),
    Param {
        name: "Range",
        location: ParamLocation::Header,
        ty: ParamType::String,
        id: false,
        required: true,
    },
];
const ID: &[Param] = &[Param::id(ParamLocation::Path, "id", ParamType::Uuid)];

const REFUSED: &[ErrorCode] = &[ErrorCode::Forbidden];
const STORED_ERRORS: &[ErrorCode] = &[
    ErrorCode::ContentUnavailable,
    ErrorCode::InvalidRequest,
    ErrorCode::RangeNotSatisfiable,
];
const FULL_ERASURE_ERRORS: &[ErrorCode] = &[ErrorCode::ContentUnavailable];
const ADD_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidName, ErrorCode::InvalidRequest];
const TARGET_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::NotFound];

const JOIN: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    JOINS,
    "StorageLending::join",
    AuthClass::Public,
    BodyClass::Auth,
)
.summary("Exchange a one-time join code for the computer's own token; every refusal is alike")
.errors(REFUSED)
.request(wire::JOIN_REQUEST)
.response(wire::JOINED);

const ORDER_WORK: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    WORK,
    "LentCopies::work",
    AuthClass::StorageMachine,
    BodyClass::Small,
)
.summary("Report the lent space and get what to do: files to erase, to fetch, to prove and to bring back")
.request(wire::SPACE_REPORT)
.response(wire::WORK);

const STORED_BLOB: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    STORED,
    "LentCopies::open",
    AuthClass::StorageMachine,
    BodyClass::None,
)
.summary("One closed range of at most 64 MiB of the stored (encrypted) bytes of a file this computer was told to fetch; anything else is 416")
.params(STORED_PARAMS)
.errors(STORED_ERRORS)
.download();

const REPORT_HELD: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    HELD,
    "LentCopies::held",
    AuthClass::StorageMachine,
    BodyClass::Commit,
)
.summary(
    "The computer holds these files whole; they count after it has answered a question about each",
)
.request(wire::HELD_REPORT)
.success(204);

const REPORT_LOST: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    LOST,
    "LentCopies::lost",
    AuthClass::StorageMachine,
    BodyClass::Commit,
)
.summary("These copies are damaged or missing on the computer; they are fetched again")
.request(wire::BLOB_IDS)
.success(204);

const REPORT_ERASED: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    ERASED,
    "LentCopies::erased",
    AuthClass::StorageMachine,
    BodyClass::Commit,
)
.summary("These copies are erased as ordered; one that was not ordered erased stays on record")
.request(wire::BLOB_IDS)
.success(204);

const ANSWER: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    ANSWERS,
    "LentCopies::answer",
    AuthClass::StorageMachine,
    BodyClass::Commit,
)
.summary("Answers to questions about whole files; the answer never says whether they were right")
.request(wire::ANSWER_REPORT)
.success(204);

const REPAIR_PIECE: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    PIECE,
    "RepairIntake::offer_piece",
    AuthClass::StorageMachine,
    BodyClass::Piece,
)
.summary("One piece of a copy the main server asked back, starting at `offset`: answers the staged length, or the decision after the last piece; 412 when it is not needed")
.params(PIECE_PARAMS)
.errors(PIECE_ERRORS)
.response(PIECE_ANSWER);

const ERASED_EVERYTHING: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    FULL_ERASURES,
    "LentCopies::erased_everything",
    AuthClass::StorageMachine,
    BodyClass::Small,
)
.summary("A removed computer has erased everything; its token stops working")
.errors(FULL_ERASURE_ERRORS)
.request(wire::NOTHING)
.success(204);

const READING_CHANNEL: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    READING,
    "LentChannels::open",
    AuthClass::StorageMachine,
    BodyClass::None,
)
.summary("A WebSocket over which the main server asks the computer for pieces of files that left the main disk")
.success(101);

const ADD_OWN: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    OWN,
    "StorageLending::add",
    AuthClass::SessionOnly,
    BodyClass::Small,
)
.summary("Add a computer that lends disk space; the join code is in this answer only")
.errors(ADD_ERRORS)
.request(wire::ADD_REQUEST)
.response(wire::ADDED);

const LIST_OWN: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    OWN,
    "StorageLending::own",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("The caller's own computers that lend disk space, and whether the caller may add one")
.response(wire::OWN_LIST);

const REMOVE_OWN: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    OWN_ONE,
    "StorageLending::remove_own",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("Remove an own computer: it is asked to erase everything at its next contact")
.params(ID)
.errors(TARGET_ERRORS)
.success(204);

const LIST_ALL: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    ALL,
    "StorageLending::all",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Every computer that lends disk space, who may add one, and since when erasing waits after a mass deletion")
.response(wire::ALL_LIST);

const REMOVE: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    ONE,
    "StorageLending::remove",
    AuthClass::Admin,
    BodyClass::None,
)
.summary("Remove any computer that lends disk space")
.params(ID)
.errors(TARGET_ERRORS)
.success(204);

const ALLOW: RouteSpec = RouteSpec::new(
    HttpMethod::Put,
    PERMISSION,
    "StorageLending::allow",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("Let a person add computers that lend disk space, or stop them adding more")
.params(ID)
.errors(TARGET_ERRORS)
.request(wire::PERMISSION)
.success(204);

const RELEASE: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    RELEASES,
    "LentEraseStop::release",
    AuthClass::Admin,
    BodyClass::Small,
)
.summary("The many files deleted within a day were meant to go: their copies are erased when their 30 days are over")
.request(wire::NOTHING)
.success(204);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(JOIN, |context, filter| {
            on(filter, machine::join).with_state(services(context))
        }),
        RouteDef::new(ORDER_WORK, |context, filter| {
            on(filter, machine::work).with_state(services(context))
        }),
        RouteDef::new(STORED_BLOB, |context, filter| {
            on(filter, machine::stored_blob).with_state(services(context))
        }),
        RouteDef::new(READING_CHANNEL, |context, filter| {
            on(filter, channel::reading_channel).with_state(services(context))
        }),
        RouteDef::new(REPORT_HELD, |context, filter| {
            on(filter, machine::held).with_state(services(context))
        }),
        RouteDef::new(REPORT_LOST, |context, filter| {
            on(filter, machine::lost).with_state(services(context))
        }),
        RouteDef::new(REPORT_ERASED, |context, filter| {
            on(filter, machine::erased).with_state(services(context))
        }),
        RouteDef::new(ANSWER, |context, filter| {
            on(filter, machine::answer).with_state(services(context))
        }),
        RouteDef::new(REPAIR_PIECE, |context, filter| {
            on(filter, machine::repair_piece).with_state(services(context))
        }),
        RouteDef::new(ERASED_EVERYTHING, |context, filter| {
            on(filter, machine::erased_everything).with_state(services(context))
        }),
        RouteDef::new(ADD_OWN, |context, filter| {
            on(filter, people::add).with_state(services(context))
        }),
        RouteDef::new(LIST_OWN, |context, filter| {
            on(filter, people::own).with_state(services(context))
        }),
        RouteDef::new(REMOVE_OWN, |context, filter| {
            on(filter, people::remove_own).with_state(services(context))
        }),
        RouteDef::new(LIST_ALL, |context, filter| {
            on(filter, people::all).with_state(services(context))
        }),
        RouteDef::new(REMOVE, |context, filter| {
            on(filter, people::remove).with_state(services(context))
        }),
        RouteDef::new(ALLOW, |context, filter| {
            on(filter, people::allow).with_state(services(context))
        }),
        RouteDef::new(RELEASE, |context, filter| {
            on(filter, people::release).with_state(services(context))
        }),
    ]
}
