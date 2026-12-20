//! The Google Drive connection of the import (AZ-4722): start Google's authorization, Google's callback, the
//! connection's state and the disconnect. 01's `DriveConnectionService` decides everything; these handlers bind,
//! call and map, and reuse the sign-in callback's cookies and redirects.
//!
//! Nothing here is logged: the callback's code and state reach only the port.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::on;
use contracts::{
    BrowserBinding, CallbackParams, DriveConnection, DriveConnectionError, DriveConnectionState,
};
use sc_clock::rfc3339;
use sc_error::{CorrelationId, ErrorCode};
use serde_json::{Value, json};

use super::cookie::CookieNames;
use super::handlers::{authorization, error_redirect, redirect, session_caller};
use super::wire::AUTHORIZATION;
use crate::problem::ApiProblem;
use crate::registry::SchemaRef;
use crate::registry::classes::{AuthClass, BodyClass, HttpMethod};
use crate::registry::request::{
    Anonymous, Answer, Services, User, cookie_value, host, query_pairs, refused, services,
};
use crate::registry::spec::{RouteDef, RouteSpec};

const CONNECTION: &str = "/api/v1/imports/google-drive/connection";
const CALLBACK: &str = "/api/v1/imports/google-drive/callback";

/// The SPA route Google's callback lands on: `connected=1`, or `error=<reason>`. 01 stores the same path.
const DRIVE_ROUTE: &str = "/imports/google-drive";
/// The person declined on Google's consent screen, or left the Drive permission unticked.
const ACCESS_DENIED: &str = "access_denied";

const BEGIN_ERRORS: &[ErrorCode] = &[ErrorCode::FeatureOff, ErrorCode::ServiceUnavailable];
const STATUS_ERRORS: &[ErrorCode] = &[ErrorCode::FeatureOff];
const DISCONNECT_ERRORS: &[ErrorCode] = &[ErrorCode::FeatureOff];
const CALLBACK_ERRORS: &[ErrorCode] = &[ErrorCode::InvalidRequest, ErrorCode::FeatureOff];

const BEGIN_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    CONNECTION,
    "DriveConnectionService::begin",
    AuthClass::SessionOnly,
    BodyClass::Small,
)
.summary("Start connecting the signed-in person's Google Drive, read-only; answers Google's authorization URL")
.errors(BEGIN_ERRORS)
.response(AUTHORIZATION);

const STATUS_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    CONNECTION,
    "DriveConnectionService::status",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("Whether the signed-in person's Google Drive is connected, and as which Google address")
.errors(STATUS_ERRORS)
.response(DRIVE_CONNECTION);

const DISCONNECT_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Delete,
    CONNECTION,
    "DriveConnectionService::disconnect",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("Disconnect Google Drive: Google is asked to revoke the token, which is deleted; copied files stay")
.errors(DISCONNECT_ERRORS)
.success(204);

/// A GET that changes state by protocol: it consumes the one-time state and stores the token.
const CALLBACK_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    CALLBACK,
    "DriveConnectionService::complete",
    AuthClass::Public,
    BodyClass::None,
)
.summary("Where Google sends the browser; 302 to the import page, connected or with the reason it was refused")
.errors(CALLBACK_ERRORS)
.mutating()
.success(302);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(BEGIN_SPEC, |context, filter| {
            on(filter, begin)
                .layer(Extension(CookieNames::new(&context.credentials)))
                .with_state(services(context))
        }),
        RouteDef::new(STATUS_SPEC, |context, filter| {
            on(filter, status).with_state(services(context))
        }),
        RouteDef::new(DISCONNECT_SPEC, |context, filter| {
            on(filter, disconnect).with_state(services(context))
        }),
        RouteDef::new(CALLBACK_SPEC, |context, filter| {
            on(filter, callback)
                .layer(Extension(CookieNames::new(&context.credentials)))
                .with_state(services(context))
        }),
    ]
}

/// 200 with Google's authorization URL; the binding cookie ties the callback to this browser.
async fn begin(
    State(services): State<Services>,
    Extension(cookies): Extension<CookieNames>,
    user: User,
) -> Answer {
    let redirect = services
        .google_drive
        .begin(&user.principal)
        .await
        .map_err(refused(user.request_id))?;
    authorization(&cookies, &redirect, StatusCode::OK, user.request_id)
}

async fn status(State(services): State<Services>, user: User) -> Answer {
    let connection = services
        .google_drive
        .status(&user.principal)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(connection_body(connection.as_ref())).into_response())
}

async fn disconnect(State(services): State<Services>, user: User) -> Answer {
    services
        .google_drive
        .disconnect(&user.principal)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Google sends the browser here. The route is public, so the session cookie is checked here: without a live one
/// the page is told `unauthenticated`. A connection redirects to the import page with `connected=1`; an untrusted
/// state, a declined consent and an unreachable Google redirect there with the reason; everything else is the
/// port's own answer (404 `feature_off`, 400 for another host).
async fn callback(
    State(services): State<Services>,
    Extension(cookies): Extension<CookieNames>,
    caller: Anonymous,
    uri: Uri,
    headers: HeaderMap,
) -> Answer {
    let request_id = caller.request_id;
    let pairs = query_pairs(&uri)
        .ok_or_else(|| ApiProblem::validation("query", "malformed", request_id))?;
    let host = host(&headers, &uri)
        .ok_or_else(|| ApiProblem::validation("host", "missing", request_id))?;
    // A browser without the cookie presents an empty binding, which matches no state row: 01 decides.
    let binding = BrowserBinding(
        cookie_value(&headers, cookies.binding_name())
            .unwrap_or_default()
            .to_owned(),
    );
    let Some(principal) = session_caller(&services, &cookies, &headers, request_id).await? else {
        return error_redirect(DRIVE_ROUTE, ErrorCode::Unauthenticated.as_str(), request_id);
    };
    let result = services
        .google_drive
        .complete(&principal, CallbackParams(pairs), &binding, &host)
        .await;
    callback_answer(result, request_id)
}

fn callback_answer(
    result: Result<DriveConnection, DriveConnectionError>,
    request_id: CorrelationId,
) -> Answer {
    match result {
        Ok(_) => redirect(&format!("{DRIVE_ROUTE}?connected=1"), request_id),
        Err(error) => match redirect_reason(&error) {
            Some(reason) => error_redirect(DRIVE_ROUTE, reason, request_id),
            None => Err(ApiProblem::from_port(error, request_id)),
        },
    }
}

/// The reasons the import page is told; the others keep the port's answer.
fn redirect_reason(error: &DriveConnectionError) -> Option<&'static str> {
    match error {
        DriveConnectionError::UntrustedState => Some(ErrorCode::InvalidRequest.as_str()),
        DriveConnectionError::Refused => Some(ACCESS_DENIED),
        DriveConnectionError::ProviderUnavailable => Some(ErrorCode::ServiceUnavailable.as_str()),
        _ => None,
    }
}

/// No row is `not_connected`; the token itself never leaves 01.
fn connection_body(connection: Option<&DriveConnection>) -> Value {
    match connection {
        None => json!({"state": "not_connected", "google_email": null, "connected_at": null}),
        Some(connection) => json!({
            "state": match connection.state {
                DriveConnectionState::Connected => "connected",
                DriveConnectionState::ReconnectNeeded => "reconnect_needed",
            },
            "google_email": connection.google_email,
            "connected_at": rfc3339(connection.connected_at),
        }),
    }
}

const DRIVE_CONNECTION: SchemaRef = SchemaRef {
    name: "GoogleDriveConnection",
    build: || {
        json!({
            "type": "object",
            "required": ["state", "google_email", "connected_at"],
            "properties": {
                "state": {
                    "type": "string",
                    "enum": ["not_connected", "connected", "reconnect_needed"],
                    "description": "reconnect_needed: Google refused the stored token; only a new connection helps."
                },
                "google_email": {"type": ["string", "null"]},
                "connected_at": {"type": ["string", "null"], "description": "RFC 3339 UTC."}
            }
        })
    },
};
