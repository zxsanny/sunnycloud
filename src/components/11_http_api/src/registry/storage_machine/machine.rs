//! What a lent computer calls: bind, one port call for the computer its token named, map. The join exchange answers
//! every refusal alike and counts it, and reads no more of a body than an exchange needs.

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::{FromRequestParts, RawPathParams, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::IntoResponse;
use contracts::StorageMachineIdentity;
use sc_error::{CorrelationId, ErrorCode};
use serde_json::Value;

use super::wire;
use crate::auth::StorageMachineCaller;
use crate::json_body::{self, malformed};
use crate::problem::ApiProblem;
use crate::registry::data_server::{offered_piece, range, stored_response};
use crate::registry::request::{
    Anonymous, Answer, BODY_LIMIT, Services, missing_layer, refused, request_id, uuid_param,
};

/// An exchange is one code of at most 256 characters.
const JOIN_BODY_LIMIT: usize = 1024;

pub(super) async fn join(
    State(services): State<Services>,
    caller: Anonymous,
    body: Body,
) -> Answer {
    let lending = &services.storage_machines.lending;
    let code = match to_bytes(body, JOIN_BODY_LIMIT).await {
        Ok(bytes) => wire::join_request(&bytes),
        Err(_) => None,
    };
    let Some(code) = code else {
        lending.note_refused_join();
        return Err(ApiProblem::code(ErrorCode::Forbidden, caller.request_id));
    };
    let joined = lending
        .join(&code)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(Json(wire::joined(&joined)).into_response())
}

/// The computer a token named, removed ones included: until files that exist only there are back, a removed computer still
/// gives them back (AZ-4747).
pub(super) struct Any {
    pub(super) machine: StorageMachineIdentity,
    request_id: CorrelationId,
}

impl FromRequestParts<Services> for Any {
    type Rejection = ApiProblem;

    async fn from_request_parts(parts: &mut Parts, state: &Services) -> Result<Self, ApiProblem> {
        let request_id = request_id(parts, state.clock.as_ref());
        match parts.extensions.get::<StorageMachineCaller>() {
            Some(StorageMachineCaller(machine)) => Ok(Any {
                machine: *machine,
                request_id,
            }),
            None => Err(missing_layer("storage machine caller", request_id)),
        }
    }
}

/// A computer in service; a removed one gets the refusal any unknown token gets.
pub(super) struct InService(Any);

impl FromRequestParts<Services> for InService {
    type Rejection = ApiProblem;

    async fn from_request_parts(parts: &mut Parts, state: &Services) -> Result<Self, ApiProblem> {
        let caller = Any::from_request_parts(parts, state).await?;
        if caller.machine.removed {
            return Err(ApiProblem::code(ErrorCode::Forbidden, caller.request_id));
        }
        Ok(InService(caller))
    }
}

/// The JSON body read with `parse`.
async fn parsed<T>(
    body: Body,
    id: CorrelationId,
    parse: impl FnOnce(&Value) -> Option<T>,
) -> Result<T, ApiProblem> {
    let body = json_body::read(body, BODY_LIMIT, id).await?;
    parse(&body).ok_or_else(|| malformed(id))
}

pub(super) async fn work(State(services): State<Services>, caller: Any, body: Body) -> Answer {
    let space = parsed(body, caller.request_id, wire::space_report).await?;
    let work = services
        .storage_machines
        .copies
        .work(caller.machine, space)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(Json(wire::work(&work)).into_response())
}

pub(super) async fn stored_blob(
    State(services): State<Services>,
    InService(caller): InService,
    params: RawPathParams,
    headers: HeaderMap,
) -> Answer {
    let blob_id = uuid_param(&params, "blob_id", caller.request_id)?;
    let range = range::requested(&headers)
        .ok()
        .flatten()
        .ok_or_else(|| ApiProblem::code(ErrorCode::RangeNotSatisfiable, caller.request_id))?;
    let body = services
        .storage_machines
        .copies
        .open(caller.machine.id, blob_id, range)
        .await
        .map_err(refused(caller.request_id))?;
    stored_response(body, Some(range), caller.request_id)
}

pub(super) async fn held(
    State(services): State<Services>,
    InService(caller): InService,
    body: Body,
) -> Answer {
    let files = parsed(body, caller.request_id, wire::held_report).await?;
    services
        .storage_machines
        .copies
        .held(caller.machine.id, &files)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn lost(State(services): State<Services>, caller: Any, body: Body) -> Answer {
    let blob_ids = parsed(body, caller.request_id, wire::blob_ids).await?;
    services
        .storage_machines
        .copies
        .lost(caller.machine.id, &blob_ids)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn erased(
    State(services): State<Services>,
    InService(caller): InService,
    body: Body,
) -> Answer {
    let blob_ids = parsed(body, caller.request_id, wire::blob_ids).await?;
    services
        .storage_machines
        .copies
        .erased(caller.machine.id, &blob_ids)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn answer(
    State(services): State<Services>,
    InService(caller): InService,
    body: Body,
) -> Answer {
    let answers = parsed(body, caller.request_id, wire::answer_report).await?;
    services
        .storage_machines
        .copies
        .answer(caller.machine.id, &answers)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn repair_piece(
    State(services): State<Services>,
    caller: Any,
    params: RawPathParams,
    uri: Uri,
    body: Body,
) -> Answer {
    let intake = services.storage_machines.repair_intake.as_ref();
    let sender = (caller.machine.id, caller.request_id);
    offered_piece(intake, sender, &params, &uri, body).await
}

pub(super) async fn erased_everything(
    State(services): State<Services>,
    caller: Any,
    body: Body,
) -> Answer {
    parsed(body, caller.request_id, wire::nothing).await?;
    services
        .storage_machines
        .copies
        .erased_everything(caller.machine)
        .await
        .map_err(refused(caller.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
