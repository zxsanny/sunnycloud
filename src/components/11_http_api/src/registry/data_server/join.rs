//! The join exchange: the one public route of the data server family. A data server sends the one-time join code
//! and its public key and gets its own token once. Everything that is not a good exchange is the same 403 and is
//! counted in `data_server_join_refusals_total`: a body larger than an exchange needs, a body that is no exchange, and
//! a code the port refuses. The body is read up to a small cap before any business work.

use std::sync::Arc;

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::response::IntoResponse;
use sc_error::{CorrelationId, ErrorCode};

use super::hub::{Hub, RequestId};
use super::wire;
use crate::problem::ApiProblem;
use crate::registry::request::{Answer, refused};

/// An exchange is a code of at most 256 characters and a public key in base64 (under 2 KiB); 4 KiB covers it with
/// room, and a body of more is no exchange.
const JOIN_BODY_LIMIT: usize = 4096;

const _: () = assert!(4 * (contracts::RECIPIENT_PUBLIC_KEY_LEN / 3 + 1) + 512 < JOIN_BODY_LIMIT);

pub(super) async fn join(State(hub): State<Arc<Hub>>, id: RequestId, body: Body) -> Answer {
    let request_id = id.0;
    let ports = hub.ports(request_id)?;
    let exchange = match to_bytes(body, JOIN_BODY_LIMIT).await {
        Ok(bytes) => wire::join_request(&bytes),
        Err(_) => None,
    };
    let Some((code, key)) = exchange else {
        return Err(refuse(&hub, request_id));
    };
    let enrolled = ports
        .enrolment
        .join(&code, key)
        .await
        .map_err(refused(request_id))?;
    Ok(Json(wire::enrolled(&enrolled)).into_response())
}

/// Counts a join the route refused itself and answers it as the port's own refusal is answered.
fn refuse(hub: &Hub, request_id: CorrelationId) -> ApiProblem {
    if let Some(ports) = hub.ports.as_deref() {
        ports.enrolment.note_refused_join();
    }
    ApiProblem::code(ErrorCode::Forbidden, request_id)
}
