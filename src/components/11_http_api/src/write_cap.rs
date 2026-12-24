//! The cap on writes under way per person (`api_v1_surface.md`, writes under way per person; AZ-4704). A write that
//! waits for its account's lock holds a database connection, so one person with many writes at once could take the
//! whole pool. A counted request is admitted after auth, keyed by the caller, before its body is read or a handler
//! takes a connection; one more than `max_writes_per_account` is 503 `overloaded` with `Retry-After`. Block and staged
//! uploads are not counted here: 03 caps them per person already (`client_protocol.md`).
//!
//! The visitors of upload links (ADR-027) have a cap of the same size of their own: all links of one owner together, since
//! they all wait for that owner's lock. It counts small files too, and each handler takes its slot once the link is open.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Request, State};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use sc_clock::Clock;
use sc_error::{BusinessError, BusinessParams, CorrelationId, DomainError, ErrorCode};
use uuid::Uuid;

use crate::account_cap::{AccountCap, AccountPermit};
use crate::auth::Authenticated;
use crate::problem::ApiProblem;
use crate::registry::{AuthClass, BodyClass, ListenerKind, RouteSpec};

/// The `Retry-After` of a refused write: a slot frees when any of the person's writes ends, usually well within it.
pub(crate) const RETRY_AFTER: Duration = Duration::from_secs(1);

/// True for the operations the cap counts: state-changing, on the public listener, by a signed-in person or device,
/// and not a block or staged upload.
pub(crate) fn counts(spec: &RouteSpec) -> bool {
    let person = matches!(
        spec.auth,
        AuthClass::Session
            | AuthClass::SessionOnly
            | AuthClass::SessionOrDevice
            | AuthClass::DeviceOnly
            | AuthClass::Admin
    );
    let capped_by_transfer = matches!(spec.body, BodyClass::Block | BodyClass::Staged);
    spec.state_changing && spec.listener == ListenerKind::Public && person && !capped_by_transfer
}

/// The writes under way of every person of this server process.
pub struct WriteCap {
    cap: Arc<AccountCap>,
    links: Arc<AccountCap>,
    clock: Arc<dyn Clock>,
}

impl WriteCap {
    /// `max_per_account` is `HttpConfig::max_writes_per_account`, at least 1 (`HttpConfig::check`).
    pub fn new(max_per_account: usize, clock: Arc<dyn Clock>) -> Arc<WriteCap> {
        Arc::new(WriteCap {
            cap: AccountCap::new(max_per_account),
            links: AccountCap::new(max_per_account),
            clock,
        })
    }

    /// Puts the cap in front of `handler` when `spec` is counted; must sit inside auth, which provides the caller.
    pub(crate) fn guard(self: &Arc<Self>, handler: MethodRouter, spec: &RouteSpec) -> MethodRouter {
        if !counts(spec) {
            return handler;
        }
        handler.route_layer(from_fn_with_state(Arc::clone(self), admit))
    }

    /// A slot for a write through an upload link of `owner`, held until the answer is ready.
    pub(crate) fn link_slot(
        &self,
        owner: Uuid,
        request_id: CorrelationId,
    ) -> Result<AccountPermit, ApiProblem> {
        self.links
            .acquire(owner)
            .ok_or_else(|| overloaded(request_id))
    }
}

fn overloaded(request_id: CorrelationId) -> ApiProblem {
    let error = BusinessError::new(
        ErrorCode::Overloaded,
        BusinessParams {
            retry_after: Some(RETRY_AFTER),
            ..BusinessParams::default()
        },
    );
    ApiProblem::new(DomainError::Business(error), request_id)
}

async fn admit(State(writes): State<Arc<WriteCap>>, request: Request, next: Next) -> Response {
    let request_id = request
        .extensions()
        .get::<CorrelationId>()
        .copied()
        .unwrap_or_else(|| CorrelationId::new(sc_ids::new_id(writes.clock.as_ref())));
    let Some(account) = request
        .extensions()
        .get::<Authenticated>()
        .map(|caller| caller.principal.account_id)
    else {
        // `guard` sits inside auth for a person's class, which always provides the caller: a wiring bug.
        let error =
            DomainError::unexpected("write cap without an authenticated caller", request_id);
        return ApiProblem::new(error, request_id).into_response();
    };
    let Some(_permit) = writes.cap.acquire(account) else {
        return overloaded(request_id).into_response();
    };
    // The slot is held until the handler's answer is ready; a client that goes away drops this future and the slot.
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{HttpMethod, document};

    fn spec(method: HttpMethod, auth: AuthClass, body: BodyClass) -> RouteSpec {
        RouteSpec::new(method, "/api/v1/probe", "Test::route", auth, body)
    }

    #[test]
    fn a_persons_writes_are_counted() {
        // Arrange
        let persons = [
            AuthClass::Session,
            AuthClass::SessionOnly,
            AuthClass::SessionOrDevice,
            AuthClass::DeviceOnly,
            AuthClass::Admin,
        ];
        let methods = [
            HttpMethod::Post,
            HttpMethod::Put,
            HttpMethod::Patch,
            HttpMethod::Delete,
        ];

        // Act
        let counted = persons.iter().all(|auth| {
            methods.iter().all(|method| {
                [
                    BodyClass::Small,
                    BodyClass::Commit,
                    BodyClass::Batch,
                    BodyClass::None,
                ]
                .into_iter()
                .all(|body| counts(&spec(*method, *auth, body)))
            })
        });

        // Assert
        assert!(counted);
    }

    #[test]
    fn reads_uploads_already_capped_and_callers_without_a_person_are_not_counted() {
        // Arrange
        let uncounted = [
            spec(HttpMethod::Get, AuthClass::Session, BodyClass::None),
            spec(HttpMethod::Head, AuthClass::Session, BodyClass::None),
            spec(HttpMethod::Post, AuthClass::Session, BodyClass::Query).read_only(),
            spec(
                HttpMethod::Put,
                AuthClass::SessionOrDevice,
                BodyClass::Block,
            ),
            spec(
                HttpMethod::Put,
                AuthClass::SessionOrDevice,
                BodyClass::Staged,
            ),
            spec(HttpMethod::Post, AuthClass::Public, BodyClass::Auth),
            spec(HttpMethod::Post, AuthClass::ShareGrant, BodyClass::Small),
            spec(HttpMethod::Put, AuthClass::Worker, BodyClass::WorkerOutput).internal(),
            spec(HttpMethod::Put, AuthClass::DataServer, BodyClass::Piece),
            spec(HttpMethod::Post, AuthClass::Session, BodyClass::Small).internal(),
        ];

        // Act
        let counted: Vec<&RouteSpec> = uncounted.iter().filter(|spec| counts(spec)).collect();

        // Assert
        assert!(counted.is_empty(), "{counted:?}");
    }

    #[test]
    fn only_counted_operations_document_the_overloaded_answer() {
        // Arrange
        fn mounted(
            _: &crate::registry::RouteContext,
            _: axum::routing::MethodFilter,
        ) -> MethodRouter {
            MethodRouter::new()
        }
        let write = RouteSpec::new(
            HttpMethod::Post,
            "/api/v1/probe/write",
            "Test::write",
            AuthClass::Session,
            BodyClass::Small,
        );
        let read = RouteSpec::new(
            HttpMethod::Get,
            "/api/v1/probe/read",
            "Test::read",
            AuthClass::Session,
            BodyClass::None,
        );
        let defs = [
            crate::registry::RouteDef::new(write, mounted),
            crate::registry::RouteDef::new(read, mounted),
        ];

        // Act
        let value: serde_json::Value =
            serde_json::from_slice(document(&defs).as_bytes()).expect("the document is JSON");
        let codes =
            |path: &str, method: &str| value["paths"][path][method]["responses"]["503"].to_string();

        // Assert
        assert!(codes("/api/v1/probe/write", "post").contains("overloaded"));
        assert!(!codes("/api/v1/probe/read", "get").contains("overloaded"));
    }
}
