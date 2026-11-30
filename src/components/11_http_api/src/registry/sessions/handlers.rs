//! One handler per session operation: bind, one `SessionService` call, map. A revocation by the caller is
//! reason `User`.

use axum::extract::{RawPathParams, State};
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::{Extension, Json};
use contracts::RevokeReason;

use super::wire;
use crate::registry::request::{Answer, Services, User, refused, uuid_param};
use crate::registry::signin::cookie::{CookieNames, cleared_session_cookie};

pub(super) async fn list(State(services): State<Services>, user: User) -> Answer {
    let sessions = services
        .sessions
        .list(user.account)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::session_list(
        &sessions,
        user.principal.session_or_device_id,
    ))
    .into_response())
}

pub(super) async fn revoke(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let session = uuid_param(&params, "id", user.request_id)?;
    services
        .sessions
        .revoke(user.account, session, RevokeReason::User)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// The cookies a sign-out answer expires, so the browser stops presenting the session at once instead of until the
/// authenticator's cache (`session_cache_ttl`) sees the revocation.
#[derive(Clone)]
pub(super) struct SignOutCookies(Vec<HeaderValue>);

impl SignOutCookies {
    pub(super) fn new(session_cookie: &str) -> Self {
        let session = cleared_session_cookie(session_cookie);
        Self(
            session
                .into_iter()
                .chain([CookieNames::cleared_refresh_cookie()])
                .collect(),
        )
    }
}

/// The id is the caller's own session, from the principal: never one from the path.
pub(super) async fn revoke_current(
    State(services): State<Services>,
    Extension(cookies): Extension<SignOutCookies>,
    user: User,
) -> Answer {
    services
        .sessions
        .revoke(
            user.account,
            user.principal.session_or_device_id,
            RevokeReason::User,
        )
        .await
        .map_err(refused(user.request_id))?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    for cookie in cookies.0 {
        response.headers_mut().append(SET_COOKIE, cookie);
    }
    Ok(response)
}
