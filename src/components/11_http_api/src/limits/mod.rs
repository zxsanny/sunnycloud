//! Layer 6 of the stack of 11 section 5: the body limit and the time limits of a route, by its `BodyClass` and
//! `Timing` (`api_v1_surface.md`, body classes and time limits).
//!
//! It is the innermost layer of a route, in front of the handler and behind the version gate and auth, so a
//! refused caller never has a body byte read. A declared length over the class limit is 413 before any byte is
//! read; a chunked body is cut at the limit; a body idle for too long, or a handler over its request time,
//! ends the request with a reset (the contract lists no status for either). A large finishing request waits for one of
//! a few places before its body is read, inside its request time.

mod body;
mod layer;
mod plan;

use std::sync::Arc;

use axum::middleware::from_fn_with_state;
use axum::routing::MethodRouter;
use sc_clock::Clock;
use tokio::sync::Semaphore;

use crate::config::HttpConfig;
use crate::metrics::HttpMetrics;
use crate::registry::RouteSpec;
use layer::{Route, enforce};
use plan::Settings;

/// A finishing request up to this size needs no place: a file of up to about 120 GiB, as before AZ-4791.
const SMALL_FINISH: u64 = 4 << 20;

/// How many larger finishing requests the server reads and runs at a time. Each holds its body, the parsed text and the
/// hashes in memory, several times its 17 MB.
const LARGE_FINISHES: usize = 4;

/// The limits of every route, built once from the configuration and applied to each route with
/// [`guard`](Self::guard).
pub struct BodyLimits {
    settings: Settings,
    metrics: Arc<HttpMetrics>,
    clock: Arc<dyn Clock>,
    /// Places for finishing requests over [`SMALL_FINISH`]; the others of the server wait for one.
    large_finishes: Semaphore,
}

impl BodyLimits {
    pub fn new(
        config: &HttpConfig,
        metrics: Arc<HttpMetrics>,
        clock: Arc<dyn Clock>,
    ) -> Arc<BodyLimits> {
        Arc::new(BodyLimits {
            settings: Settings::from_config(config),
            metrics,
            clock,
            large_finishes: Semaphore::new(LARGE_FINISHES),
        })
    }

    /// Puts the limits of `spec` in front of `handler`. Like auth, it runs only for a request that matched
    /// the route.
    pub(crate) fn guard(self: &Arc<Self>, handler: MethodRouter, spec: &RouteSpec) -> MethodRouter {
        let route = Arc::new(Route {
            limits: Arc::clone(self),
            class: spec.body,
            timing: spec.timing,
        });
        handler.route_layer(from_fn_with_state(route, enforce))
    }
}
