use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use contracts::Actor;
use sc_clock::Clock;
use sc_error::{CorrelationId, ErrorCode};

use crate::auth::{Authenticated, DataServerCaller};
use crate::problem::ApiProblem;
use crate::registry::request::{missing_layer, request_id};
use crate::services::DataServerServices;

/// What every data server handler holds: the data server ports when 12 wired them, and the clock that gives a fresh
/// request id to a router mounted without the request-id layer.
pub(super) struct Hub {
    pub(super) ports: Option<Arc<DataServerServices>>,
    pub(super) clock: Arc<dyn Clock>,
}

impl Hub {
    /// The ports, or the one refusal every caller of an unwired server gets.
    pub(super) fn ports(
        &self,
        request_id: CorrelationId,
    ) -> Result<&DataServerServices, ApiProblem> {
        self.ports
            .as_deref()
            .ok_or_else(|| ApiProblem::code(ErrorCode::Forbidden, request_id))
    }
}

/// The request id of a route that has no authenticated caller (the join exchange).
pub(super) struct RequestId(pub(super) CorrelationId);

impl FromRequestParts<Arc<Hub>> for RequestId {
    type Rejection = ApiProblem;

    async fn from_request_parts(parts: &mut Parts, hub: &Arc<Hub>) -> Result<Self, ApiProblem> {
        Ok(RequestId(request_id(parts, hub.clock.as_ref())))
    }
}

/// The caller of a data server route: the id the token check put into the request, never one the request names.
pub(super) struct Caller {
    pub(super) data_server_id: uuid::Uuid,
    pub(super) request_id: CorrelationId,
}

impl FromRequestParts<Arc<Hub>> for Caller {
    type Rejection = ApiProblem;

    async fn from_request_parts(parts: &mut Parts, hub: &Arc<Hub>) -> Result<Self, ApiProblem> {
        let request_id = request_id(parts, hub.clock.as_ref());
        match parts.extensions.get::<DataServerCaller>() {
            Some(DataServerCaller(id)) => Ok(Caller {
                data_server_id: *id,
                request_id,
            }),
            None => Err(missing_layer("data server caller", request_id)),
        }
    }
}

/// The signed-in admin of an admin data server route.
pub(super) struct Operator {
    pub(super) actor: Actor,
    pub(super) request_id: CorrelationId,
}

impl FromRequestParts<Arc<Hub>> for Operator {
    type Rejection = ApiProblem;

    async fn from_request_parts(parts: &mut Parts, hub: &Arc<Hub>) -> Result<Self, ApiProblem> {
        let request_id = request_id(parts, hub.clock.as_ref());
        match parts.extensions.get::<Authenticated>() {
            Some(caller) => Ok(Operator {
                actor: Actor::Admin(caller.principal.clone()),
                request_id,
            }),
            None => Err(missing_layer("authenticated caller", request_id)),
        }
    }
}
