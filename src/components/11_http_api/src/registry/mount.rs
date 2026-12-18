use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::Extension;
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use sc_clock::Clock;
use sc_error::{BusinessError, CorrelationId, DomainError};

use super::RouteContext;
use super::classes::{HttpMethod, ListenerKind};
use super::spec::RouteDef;
use crate::auth::protect;
use crate::problem::ApiProblem;
use crate::spa::SpaBundle;

/// The two routers generated from one registry.
pub struct Routers {
    pub public: Router,
    pub internal: Router,
}

/// The only place a route is added to a router. The public router answers every other `/api` path, the ops paths
/// and the `/test` and `/internal` trees with a 404 problem, and every other read with the bundle's index (a 404
/// problem without a bundle); the internal router answers every other path with a 404 problem.
pub fn mount(defs: &[RouteDef], context: &RouteContext, spa: Option<Arc<SpaBundle>>) -> Routers {
    let clock = Arc::clone(&context.services.clock);
    let public = router_for(defs, context, ListenerKind::Public).fallback({
        let clock = Arc::clone(&clock);
        move |method: Method, uri: Uri, request_id: Option<Extension<CorrelationId>>| {
            let spa = spa.clone();
            let clock = Arc::clone(&clock);
            async move {
                let request_id = request_id_of(request_id, clock.as_ref());
                public_fallback(&method, &uri, spa.as_deref(), request_id)
            }
        }
    });
    let internal = router_for(defs, context, ListenerKind::Internal).fallback(
        move |request_id: Option<Extension<CorrelationId>>| {
            let clock = Arc::clone(&clock);
            async move { not_found(request_id_of(request_id, clock.as_ref())) }
        },
    );
    Routers { public, internal }
}

/// The methods declared on one path.
struct PathEntry {
    handler: MethodRouter,
    get: bool,
    head: bool,
}

/// axum answers HEAD from a GET handler. A HEAD that no operation declares is refused instead, so the
/// router answers exactly the documented operations.
fn router_for(defs: &[RouteDef], context: &RouteContext, listener: ListenerKind) -> Router {
    let mut by_path: BTreeMap<&str, PathEntry> = BTreeMap::new();
    for def in defs.iter().filter(|def| def.spec.listener == listener) {
        let handler = context
            .body_limits
            .guard((def.mount)(context, def.spec.method.filter()), &def.spec);
        let handler = context.csrf.guard(handler, def.spec.method);
        // Inside auth (it needs the caller), outside the body limits (a refused write reads no body byte).
        let handler = context.write_cap.guard(handler, &def.spec);
        let handler = protect(
            handler,
            def.spec.auth,
            &context.services,
            context.data_servers.as_deref(),
            &context.credentials,
        );
        let handler = context.version_gate.guard(handler, def.spec.auth);
        let (get, head) = (
            def.spec.method == HttpMethod::Get,
            def.spec.method == HttpMethod::Head,
        );
        let entry = match by_path.remove(def.spec.path) {
            Some(existing) => PathEntry {
                handler: existing.handler.merge(handler),
                get: existing.get || get,
                head: existing.head || head,
            },
            None => PathEntry { handler, get, head },
        };
        by_path.insert(def.spec.path, entry);
    }
    by_path
        .into_iter()
        .fold(Router::new(), |router, (path, entry)| {
            let handler = if entry.get && !entry.head {
                entry.handler.head(refuse_head)
            } else {
                entry.handler
            };
            router.route(path, handler)
        })
}

async fn refuse_head() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}

/// The ops listener's paths: 404 on the public listener, never the index (IT-11-9).
const OPS_PATHS: [&str; 3] = ["/healthz", "/readyz", "/metrics"];
/// Trees the web app never owns: the API itself, and the test-clock and internal routes, which are 404 on the
/// public listener in every image (IT-11-9, FT-N-35).
const RESERVED_TREES: [&str; 3] = ["/api", "/test", "/internal"];

/// The raw path, case-sensitive and undecoded: `/API/x` or `/%61pi/x` is a web app path, as the router sees it.
fn is_reserved(path: &str) -> bool {
    OPS_PATHS.contains(&path)
        || RESERVED_TREES.iter().any(|tree| {
            path.strip_prefix(tree)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
}

fn public_fallback(
    method: &Method,
    uri: &Uri,
    spa: Option<&SpaBundle>,
    request_id: CorrelationId,
) -> Response {
    let path = uri.path();
    let reads = matches!(*method, Method::GET | Method::HEAD);
    match spa {
        Some(bundle) if reads && !is_reserved(path) => bundle.serve(method, path),
        _ => not_found(request_id),
    }
}

/// The id the request layer assigned; a router mounted without that layer takes a fresh one.
fn request_id_of(assigned: Option<Extension<CorrelationId>>, clock: &dyn Clock) -> CorrelationId {
    match assigned {
        Some(Extension(id)) => id,
        None => CorrelationId::new(sc_ids::new_id(clock)),
    }
}

fn not_found(request_id: CorrelationId) -> Response {
    ApiProblem::new(
        DomainError::Business(BusinessError::not_found()),
        request_id,
    )
    .into_response()
}
