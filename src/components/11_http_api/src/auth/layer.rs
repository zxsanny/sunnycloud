use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use contracts::{
    Authenticator, AuthenticatorError, DataServerAuthError, DataServerAuthenticator, Principal,
    PrincipalKind, Role, Scope, StorageMachineAuthenticator, StorageMachineIdentity,
    WorkerAuthenticator,
};
use sc_clock::Clock;
use sc_error::CorrelationId;
use sc_observability::log_error;
use uuid::Uuid;

use super::format::{CredentialFormat, CredentialSource, bearer};
use crate::problem::ApiProblem;
use crate::registry::AuthClass;
use crate::services::{ApiServices, DataServerServices};

/// The response header that carries a rotated data server token (`ports.md` 21, `DataServerIdentity`). Sent on the
/// answer to the authenticated request that minted it, whatever that answer is, and never logged.
pub const ROTATED_TOKEN_HEADER: &str = "sunnycloud-rotated-token";

/// The data server of a data server route, put into the request extensions after its token passed. Handlers take the
/// data server id from it, never from the path, the query or the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataServerCaller(pub Uuid);

/// The lent computer of a storage machine route, put into the request extensions after its token passed. It may be a
/// removed one, which is answered on two routes only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageMachineCaller(pub StorageMachineIdentity);

/// The caller of a user route, put into the request extensions after auth passes. Handlers read it with
/// `Extension<Authenticated>` and take the account from it, never from the path, query or body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authenticated {
    pub principal: Principal,
    /// True for an admin session: the one caller who may open a retained revision.
    pub retained_ok: bool,
    pub source: CredentialSource,
}

/// What an auth class asks of the request.
#[derive(Clone, Copy)]
enum Requirement {
    /// No check: `Public`, and `ShareGrant` which 06 resolves in the handler.
    Open,
    /// The worker secret, checked by 08 alone.
    Worker,
    /// A principal that 01's `require` accepts for the scope.
    User(Scope),
    /// A device token; 01 has no scope for it.
    Device,
    /// The data server's own token, checked by 21 alone.
    DataServer,
    /// The lent computer's own token, checked by 21 alone.
    StorageMachine,
}

fn requirement(class: AuthClass) -> Requirement {
    match class {
        AuthClass::Public | AuthClass::ShareGrant => Requirement::Open,
        AuthClass::Worker => Requirement::Worker,
        AuthClass::DataServer => Requirement::DataServer,
        AuthClass::StorageMachine => Requirement::StorageMachine,
        AuthClass::Session | AuthClass::SessionOnly => Requirement::User(Scope::SessionOnly),
        AuthClass::SessionOrDevice => Requirement::User(Scope::SessionOrDevice),
        AuthClass::Admin => Requirement::User(Scope::Admin),
        AuthClass::DeviceOnly => Requirement::Device,
    }
}

struct AuthState {
    requirement: Requirement,
    format: CredentialFormat,
    authenticator: Arc<dyn Authenticator>,
    worker_auth: Arc<dyn WorkerAuthenticator>,
    /// `None` when no data server is wired: every request of the class is then refused as any other bad token.
    data_server_auth: Option<Arc<dyn DataServerAuthenticator>>,
    storage_machine_auth: Arc<dyn StorageMachineAuthenticator>,
    clock: Arc<dyn Clock>,
}

/// Puts the auth of `class` in front of `handler`. It runs only for a request that matched the route, so a
/// wrong method is still 405, and before any handler extractor, so no body byte is read for a refused request.
pub(crate) fn protect(
    handler: MethodRouter,
    class: AuthClass,
    services: &ApiServices,
    data_servers: Option<&DataServerServices>,
    format: &CredentialFormat,
) -> MethodRouter {
    let requirement = requirement(class);
    if matches!(requirement, Requirement::Open) {
        return handler;
    }
    let state = Arc::new(AuthState {
        requirement,
        format: format.clone(),
        authenticator: Arc::clone(&services.authenticator),
        worker_auth: Arc::clone(&services.worker_auth),
        data_server_auth: data_servers.map(|ports| Arc::clone(&ports.authenticator)),
        storage_machine_auth: Arc::clone(&services.storage_machines.authenticator),
        clock: Arc::clone(&services.clock),
    });
    handler.route_layer(from_fn_with_state(state, authorize))
}

async fn authorize(
    State(state): State<Arc<AuthState>>,
    mut request: Request,
    next: Next,
) -> Response {
    let request_id = request
        .extensions()
        .get::<CorrelationId>()
        .copied()
        .unwrap_or_else(|| CorrelationId::new(sc_ids::new_id(state.clock.as_ref())));
    let mut rotated = None;
    match state.requirement {
        Requirement::Open => {}
        Requirement::DataServer => match data_server(&state, request.headers()).await {
            Ok(identity) => {
                request
                    .extensions_mut()
                    .insert(DataServerCaller(identity.id));
                rotated = identity.rotated_token;
            }
            Err(refusal) => return ApiProblem::from_port(refusal, request_id).into_response(),
        },
        Requirement::StorageMachine => {
            let presented = bearer(request.headers()).unwrap_or_default();
            match state.storage_machine_auth.authenticate(presented).await {
                Ok(identity) => {
                    request
                        .extensions_mut()
                        .insert(StorageMachineCaller(identity));
                }
                Err(refusal) => return ApiProblem::from_port(refusal, request_id).into_response(),
            }
        }
        Requirement::Worker => {
            // Only the bearer goes to 08; a cookie or a missing header reaches it as an empty bearer so its
            // refusal count stays complete, and 01 is never asked.
            let presented = bearer(request.headers()).unwrap_or_default();
            match state.worker_auth.authenticate(presented).await {
                Ok(identity) => {
                    request.extensions_mut().insert(identity);
                }
                Err(refusal) => return ApiProblem::from_port(refusal, request_id).into_response(),
            }
        }
        Requirement::User(_) | Requirement::Device => {
            match user(&state, request.headers(), request_id).await {
                Ok(caller) => {
                    request.extensions_mut().insert(caller);
                }
                Err(problem) => return problem.into_response(),
            }
        }
    }
    let mut response = next.run(request).await;
    if let Some(token) = rotated {
        match HeaderValue::from_str(token.expose()) {
            Ok(mut value) => {
                value.set_sensitive(true);
                response
                    .headers_mut()
                    .insert(HeaderName::from_static(ROTATED_TOKEN_HEADER), value);
            }
            // The token stays pending and is minted again at the next contact; the log line has no token.
            Err(_) => log_error!(
                "rotated data server token is not a header value",
                request_id = request_id
            ),
        }
    }
    response
}

/// Only the bearer goes to 21; a cookie or a missing header reaches it as an empty bearer so its refusal count stays
/// complete. With no data server wired the answer is the same refusal.
async fn data_server(
    state: &AuthState,
    headers: &HeaderMap,
) -> Result<contracts::DataServerIdentity, DataServerAuthError> {
    let Some(authenticator) = &state.data_server_auth else {
        return Err(DataServerAuthError::Forbidden);
    };
    authenticator
        .authenticate(bearer(headers).unwrap_or_default())
        .await
}

async fn user(
    state: &AuthState,
    headers: &HeaderMap,
    request_id: CorrelationId,
) -> Result<Authenticated, ApiProblem> {
    let refuse = |error: AuthenticatorError| ApiProblem::from_port(error, request_id);
    let (credential, source) = state
        .format
        .credential(headers)
        .ok_or_else(|| refuse(AuthenticatorError::Unauthenticated))?;
    let principal = state
        .authenticator
        .authenticate(credential)
        .await
        .map_err(refuse)?;
    match state.requirement {
        Requirement::User(scope) => state
            .authenticator
            .require(&principal, scope)
            .map_err(refuse)?,
        Requirement::Device if principal.kind != PrincipalKind::Device => {
            return Err(refuse(AuthenticatorError::Forbidden));
        }
        Requirement::Device
        | Requirement::Open
        | Requirement::Worker
        | Requirement::DataServer
        | Requirement::StorageMachine => {}
    }
    let retained_ok = principal.kind == PrincipalKind::Session && principal.role == Role::Admin;
    Ok(Authenticated {
        principal,
        retained_ok,
        source,
    })
}
