//! One handler per data server operation: bind, call the one port method for the data server the token named, map.
//! Auth has already run, so no body byte of a refused request was read and `Caller` is always a real data server.

use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{RawPathParams, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use contracts::{ByteRange, ByteStream, RepairIntake};
use sc_error::{CorrelationId, ErrorCode};

use super::hub::{Caller, Hub};
use super::{range, wire};
use crate::content;
use crate::json_body;
use crate::problem::ApiProblem;
use crate::registry::request::{
    Answer, BODY_LIMIT, byte_stream, query_number, query_uuid, refused, uuid_param,
};

/// The page size of the wanted list and the repair needs when the data server names none (`CopySettings::page_size`).
const DEFAULT_PAGE_LIMIT: u32 = 500;

pub(super) async fn key_bundle(State(hub): State<Arc<Hub>>, caller: Caller) -> Answer {
    let bundle = hub
        .ports(caller.request_id)?
        .key_delivery
        .sealed_bundle(caller.data_server_id)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(Json(wire::bundle(&bundle)).into_response())
}

/// Reads only: the gate of the newest key names the enrolled data servers that confirmed keys but not that one; one
/// that never confirmed is not in it, so the bundle version it holds decides (its check lists "no key bundle").
pub(super) async fn readiness(State(hub): State<Arc<Hub>>, caller: Caller) -> Answer {
    let ports = hub.ports(caller.request_id)?;
    let gate = ports
        .key_delivery
        .newest_gate()
        .await
        .map_err(refused(caller.request_id))?;
    let held = !gate.missing.contains(&caller.data_server_id);
    Ok(Json(wire::readiness(&ports.release, held)).into_response())
}

pub(super) async fn confirm_keys(
    State(hub): State<Arc<Hub>>,
    caller: Caller,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let version = integer_param::<i64>(&params, "version", caller.request_id)?;
    let body = json_body::read(body, BODY_LIMIT, caller.request_id).await?;
    let key_ids = wire::confirm_request(&body, caller.request_id)?;
    let confirmed = hub
        .ports(caller.request_id)?
        .key_delivery
        .confirm(caller.data_server_id, version, &key_ids)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(Json(wire::confirmed(confirmed)).into_response())
}

pub(super) async fn wanted(State(hub): State<Arc<Hub>>, caller: Caller, uri: Uri) -> Answer {
    let (after, limit) = page_query(&uri, caller.request_id)?;
    let page = hub
        .ports(caller.request_id)?
        .copy_source
        .wanted(caller.data_server_id, after, limit)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(Json(wire::wanted(&page)).into_response())
}

pub(super) async fn repair_needs(State(hub): State<Arc<Hub>>, caller: Caller, uri: Uri) -> Answer {
    let (after, limit) = page_query(&uri, caller.request_id)?;
    let page = hub
        .ports(caller.request_id)?
        .copy_source
        .needs_repair(caller.data_server_id, after, limit)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(Json(wire::repair_needs(&page)).into_response())
}

/// The stored bytes of one file, whole (200) or one closed range (206). Any other `Range` is 416.
pub(super) async fn stored_blob(
    State(hub): State<Arc<Hub>>,
    caller: Caller,
    params: RawPathParams,
    headers: HeaderMap,
) -> Answer {
    let blob_id = uuid_param(&params, "blob_id", caller.request_id)?;
    let range = range::requested(&headers)
        .map_err(|()| ApiProblem::code(ErrorCode::RangeNotSatisfiable, caller.request_id))?;
    let body = hub
        .ports(caller.request_id)?
        .copy_source
        .open_stored(caller.data_server_id, blob_id, range)
        .await
        .map_err(refused(caller.request_id))?;
    stored_response(body, range, caller.request_id)
}

/// Stored bytes as an answer: 200 for a whole file, 206 for a range.
pub(in crate::registry) fn stored_response(
    body: ByteStream,
    range: Option<ByteRange>,
    request_id: CorrelationId,
) -> Answer {
    let mut response = Response::new(content::stream(body, request_id));
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if let Some(range) = range {
        *response.status_mut() = StatusCode::PARTIAL_CONTENT;
        // The port carries no total size, so the length is unknown (`*`); the end is the one asked for.
        let value = format!("bytes {}-{}/*", range.start, range.end);
        let value = HeaderValue::try_from(value)
            .map_err(|_| ApiProblem::code(ErrorCode::Internal, request_id))?;
        response.headers_mut().insert(header::CONTENT_RANGE, value);
    }
    Ok(response)
}

/// One piece of a repair offer: an empty body asks where to start, a piece at another offset is answered with the
/// staged length. The body is the neutral stream, never collected.
pub(super) async fn repair_piece(
    State(hub): State<Arc<Hub>>,
    caller: Caller,
    params: RawPathParams,
    uri: Uri,
    body: Body,
) -> Answer {
    let intake = &hub.ports(caller.request_id)?.repair_intake;
    let sender = (caller.data_server_id, caller.request_id);
    offered_piece(intake.as_ref(), sender, &params, &uri, body).await
}

/// The piece of a repair offer by the sender its token named, a data server or a lent computer.
pub(in crate::registry) async fn offered_piece(
    intake: &dyn RepairIntake,
    (sender_id, request_id): (uuid::Uuid, CorrelationId),
    params: &RawPathParams,
    uri: &Uri,
    body: Body,
) -> Answer {
    let blob_id = uuid_param(params, "blob_id", request_id)?;
    let offset = integer_param::<u64>(params, "offset", request_id)?;
    let stored_len = query_number::<u64>(uri, "stored_len", request_id)?
        .ok_or_else(|| ApiProblem::validation("stored_len", "required", request_id))?;
    let outcome = intake
        .offer_piece(sender_id, blob_id, stored_len, offset, byte_stream(body))
        .await
        .map_err(refused(request_id))?;
    Ok(Json(wire::piece_answer(outcome)).into_response())
}

/// `after` and `limit` of a page; the port clamps the limit.
fn page_query(
    uri: &Uri,
    request_id: CorrelationId,
) -> Result<(Option<uuid::Uuid>, u32), ApiProblem> {
    let after = query_uuid(uri, "after", request_id)?;
    let limit = query_number(uri, "limit", request_id)?.unwrap_or(DEFAULT_PAGE_LIMIT);
    Ok((after, limit))
}

/// The `{name}` of the route as a non-negative integer; anything else is a 400 for that field.
pub(super) fn integer_param<T: std::str::FromStr>(
    params: &RawPathParams,
    name: &'static str,
    request_id: CorrelationId,
) -> Result<T, ApiProblem> {
    params
        .iter()
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| value.parse().ok())
        .ok_or_else(|| ApiProblem::validation(name, "malformed", request_id))
}
