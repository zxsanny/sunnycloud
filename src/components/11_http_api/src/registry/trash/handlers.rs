//! Bind, call the one `TreeTrash` method, map the result. The account is the principal's.

use axum::Json;
use axum::extract::{RawPathParams, State};
use axum::http::Uri;
use axum::response::IntoResponse;

use super::wire::{self, DEFAULT_LIMIT, MAX_LIMIT};
use crate::registry::request::{
    Answer, Services, User, query_number, query_text, refused, uuid_param,
};

pub(super) async fn list(State(services): State<Services>, user: User, uri: Uri) -> Answer {
    let after = query_text(&uri, "after", user.request_id)?;
    let limit = query_number(&uri, "limit", user.request_id)?
        .unwrap_or(DEFAULT_LIMIT)
        .clamp(1, MAX_LIMIT);
    let page = services
        .trash
        .list_trash(user.account, after.as_deref(), limit)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::page(&page)).into_response())
}

pub(super) async fn restore(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    let restored = services
        .trash
        .restore_from_trash(user.account, id)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::restored(&restored)).into_response())
}
