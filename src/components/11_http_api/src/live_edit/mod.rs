//! Live editing of one file (`live_edit.md`, ADR-025): a WebSocket between a browser and the file's room in 22, for the
//! caller's own file and for one in a share.
//!
//! The handshake checks what `/api/v1/realtime` checks. The file itself is looked at after the upgrade, because a
//! browser cannot read the status of a refused one: every refusal of a file is a close code.

mod frames;
mod session;

use std::sync::Arc;
use std::time::Duration;

use axum::Extension;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{RawPathParams, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::on;
use contracts::{LiveCaller, LiveEditing};
use sc_error::{BusinessError, BusinessParams, CorrelationId, DomainError, ErrorCode};
use uuid::Uuid;

use self::session::Connection;
use super::auth::Authenticated;
use super::csrf::CsrfGuard;
use super::problem::ApiProblem;
use super::registry::{
    AuthClass, BodyClass, HttpMethod, Param, ParamLocation, ParamType, RouteContext, RouteDef,
    RouteSpec,
};
use super::services::ApiServices;
use crate::account_cap::AccountCap;
use crate::realtime::RealtimeLimits;

/// Open files per person and route.
const SOCKETS: usize = 8;
/// A paste as large as the file limit fits.
const MAX_MESSAGE: usize = 5 << 19;
const RETRY_AFTER: Duration = Duration::from_secs(5);

const SHARE: Param = Param::id(ParamLocation::Path, "share_id", ParamType::Uuid);
const ID: Param = Param::id(ParamLocation::Path, "id", ParamType::Uuid);
const ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::CsrfRejected,
    ErrorCode::RateLimited,
];

const OWN: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    "/api/v1/nodes/{id}/live",
    "LiveEditing::enter",
    AuthClass::Session,
    BodyClass::None,
)
.params(&[ID])
.summary("A WebSocket for editing one file together with others (live_edit.md)")
.success(101)
.errors(ERRORS);

const SHARED: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    "/api/v1/received-shares/{share_id}/nodes/{id}/live",
    "LiveEditing::enter",
    AuthClass::Session,
    BodyClass::None,
)
.params(&[SHARE, ID])
.summary("A WebSocket for editing one shared file together with others (live_edit.md)")
.success(101)
.errors(ERRORS);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(OWN, |context, filter| {
            on(filter, connect).with_state(LiveSockets::new(context))
        }),
        RouteDef::new(SHARED, |context, filter| {
            on(filter, connect).with_state(LiveSockets::new(context))
        }),
    ]
}

struct LiveSockets {
    services: Arc<ApiServices>,
    csrf: Arc<CsrfGuard>,
    limits: RealtimeLimits,
    cap: Arc<AccountCap>,
    /// `None` answers every file as one that is not there.
    rooms: Option<Arc<dyn LiveEditing>>,
}

impl LiveSockets {
    fn new(context: &RouteContext) -> Arc<Self> {
        Arc::new(LiveSockets {
            services: Arc::clone(&context.services),
            csrf: Arc::clone(&context.csrf),
            limits: context.realtime,
            cap: AccountCap::new(SOCKETS),
            rooms: context.live_edit.clone(),
        })
    }
}

async fn connect(
    State(live): State<Arc<LiveSockets>>,
    Extension(caller): Extension<Authenticated>,
    request_id: Option<Extension<CorrelationId>>,
    params: RawPathParams,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let request_id = request_id.map_or_else(
        || CorrelationId::new(sc_ids::new_id(live.services.clock.as_ref())),
        |Extension(id)| id,
    );
    if !live.csrf.origin_is_public(&headers) {
        return ApiProblem::code(ErrorCode::CsrfRejected, request_id).into_response();
    }
    let read = |name: &'static str| {
        let given = params.iter().find(|(key, _)| *key == name);
        given.map(|(_, value)| {
            Uuid::parse_str(value)
                .map_err(|_| ApiProblem::validation(name, "not_a_uuid", request_id))
        })
    };
    let (node, share) = match (read("id"), read("share_id").transpose()) {
        (Some(Ok(node)), Ok(share)) => (node, share),
        (Some(Err(problem)), _) | (_, Err(problem)) => return problem.into_response(),
        (None, _) => return ApiProblem::code(ErrorCode::NotFound, request_id).into_response(),
    };
    let Some(permit) = live.cap.acquire(caller.principal.account_id) else {
        let error = BusinessError::new(
            ErrorCode::RateLimited,
            BusinessParams {
                retry_after: Some(RETRY_AFTER),
                ..BusinessParams::default()
            },
        );
        return ApiProblem::new(DomainError::Business(error), request_id).into_response();
    };
    let connection = Connection {
        live,
        caller: LiveCaller {
            account: caller.principal.account_id,
            label: caller.principal.label.clone(),
            share,
        },
        principal: caller.principal,
        node,
        _permit: permit,
    };
    upgrade
        .max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        .read_buffer_size(4 * 1024)
        .write_buffer_size(0)
        .on_upgrade(move |socket| session::run(socket, connection))
}
